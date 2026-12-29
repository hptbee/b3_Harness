# Changelog

All notable changes to **B3 Harness** are documented in this file.
Verification scope follows B3 honesty rules: deterministic native CLI/test suites are executed locally and in CI; live IDE hook/slash discovery and billed token telemetry remain `NOT_VERIFIED` / `UNKNOWN` unless explicitly cited.

## [Unreleased] — v2.9.8 Reliability & Correctness Hotfix

Candidate package version 2.9.8; not a published release. This scope addresses reproducible correctness defects and portable test fixtures. Existing published installation pins remain v2.9.7 until publication.

- **Configuration mutation:** Serialize cooperating native configuration writers across read/validate/modify/publication, including applicable personal/project dependencies and explicit/optional initialization. Distinct-key concurrent writes no longer silently lose successful updates in the tested fixtures; held locks fail closed, historical comments survive, and normal dry-run remains read-only. Abandoned locks require explicit safe recovery. Optional layers blocked by a verified plain-file ancestor retain independent target writes; ambiguous permissions and held locks still fail closed. Implicit run-context routing verifies actual Git topology while preserving explicit root and inherit alternatives. See [T002 evidence](research/validation/v2-9-8-t002-config-concurrency.md).
- **Git topology and snapshots:** Prefer verified bare roots over enclosing checkouts; malformed or unsupported administrative boundaries do not silently select an enclosing identity. Preserve index modification time when taking working-tree snapshots so Git can detect same-size/racy changes correctly. See [T003 evidence](research/validation/v2-9-8-t003-git-topology.md).
- **JSON and PR evidence:** Restrict raw JSON boundary whitespace to the JSON grammar, retaining existing contiguous leading BOM and duplicate-key policy. Harden complete paginated PR feedback evidence and fail closed on malformed or incomplete pagination rather than treating incomplete observations as complete. See [T004](research/validation/v2-9-8-t004-json-grammar.md) and [T005](research/validation/v2-9-8-t005-pagination.md).
- **Portable validation:** Reconstruct historical Linux ancestry-dependent failures and isolate fixtures intended to be outside Git; strengthen actual prune/state identity assertions. Historical RED and unavailable source audit identities remain explicit. See [T001](research/validation/v2-9-8-t001-linux-discrepancy.md) and [T006](research/validation/v2-9-8-t006-fixture-isolation.md).
- No new Cargo dependencies, commands, roles, protocol schemas or default context expansion. Rust MSRV remains 1.75. Final candidate platform, packaging and formal review verification remain separate gates; no new performance or review-effectiveness claim.

## [2.9.7] - Root Cause & Recurrence Prevention (`2026-12-29`)

Audits daily development workflows using existing capabilities first. Retains 14 slash commands, zero Cargo dependencies and Rust 1.75 MSRV. Static always-on context remains 13,567 B, zero warnings; runtime tokens UNKNOWN.

- **Change impact and code navigation:** Clarified on-demand path/symbol identity, caller and re-export tracing, unavailable-tool versus zero-result distinction, and conservative test widening for unresolved dynamic references (#164). Public formatter controls repeated direct, unchanged, dynamic and unrelated namesake consumers; existing scope/impact selection, diff hygiene and narrow/full verification mechanisms retained after targeted audits (#158, #160, #165).
- **Review, regression and verification:** Characterized delta review, ledger freshness, diagnostic failure classes, optional Vitest proof compatibility and root/sibling regression replay (#159, #162, #166, #168, #169). Existing receipt, convergence, independent review and freshness gates retained; unsupported proof paths and unsubstantiated changes deferred. No new generalized tracker, parser, automatic test selector or recurrence mechanism.
- **Review ledger reconciliation:** Extend the existing native review-ledger action for legitimate inventory and candidate evolution; retain consumed charges, cap, unresolved findings and immutable predecessor evidence, invalidate unsupported dependency and stale review evidence, and report remaining mandatory-charge deficits. No reset or cap increase by ordinary reconciliation. Existing live IDE policy is optional; legacy same-HEAD delta behavior and unresolved coordinated Bugbot recovery remain explicitly bounded.
- **Adaptive Review Budget:** Extend the read-only native capacity proposal with an explicit bounded transition for verified material scope growth. Recalculate the existing standard absolute ceiling only when eligible; preserve historical charges, blockers, findings, review obligations and exhaustion. Ordinary updates cannot raise the cap; no reset, additive grants or review/merge waiver. The owner revised T022 from per-amendment authenticated approval to deterministic eligibility; see the [T022 evidence](research/validation/v2-9-7-t022-capacity-amendment.md).
- **Extended engineering-quality controls:** Strengthen existing first-pass intent promotion and bounded counterexample selection, lexical JS/TS arrow recognition with explicit unresolved-consumer widening, semantic root/sibling disposition, frozen independent review cohorts and dependency-ordered consolidation, per-finding original/preservation/sibling witness binding (including fixer receipt reuse), and bounded material-risk reviewer counterexamples. Preserve all existing roles, commands, dependencies, specialist/final-review gates, context limits and review budgets. Public deterministic replay and eight nonblind independent implementation attempts tied (4/4 accepted in each arm); quality improvement, recurrence or review-round reduction, runtime tokens and real-world effectiveness are not demonstrated. See the [extension pilot](research/validation/v2-9-7-extension-pilot-results.md).
- **Portable test fixture:** Corrected the S41 resume/recovery regression fixture's optional-excerpt assumptions and portable shell/actual marker checks (#161, #163). Production renderer, trimming policy, required evidence and redaction gates unchanged.
- **Field validation and documentation:** Updated installation, adapter, review-gate and evaluation documentation for the existing published release (#167). Repeated public known-answer field controls; baseline and integrated manual selections tied. Windows native adapter mapping validated, and pre-version Linux source build/smoke plus four targeted native checks observed (#170). These are not live IDE workflows or final-version platform readiness. At T011, live host workflow activation and macOS runtime were NOT_VERIFIED and final candidate Linux verification was pending; GitHub Actions DEFERRED_BY_OWNER. No measured reduction in review rounds, defect recurrence, escapes, tokens, latency or cost; lifecycle effectiveness UNKNOWN. OBS-01/02 remain reserved for v2.9.9.


- **Release validation policy:** Effective v2.9.7, representative live IDE workflow checks across Cursor, Codex, Claude Code and Antigravity are OPTIONAL; the v2.9.7 campaign was DEFERRED_BY_OWNER / NOT_VERIFIED for these checks. Windows and Linux native validation remain mandatory; macOS native validation is conditional on distribution, actual platform impact and applicable stronger contracts. Unresolved applicability blocks readiness; deferred, unexecuted evidence is NOT_VERIFIED, not PASS. Native adapter tests, independent review, verification and security gates remain mandatory; hosted Actions remain DEFERRED_BY_OWNER. See [release validation policy](docs/roadmap.md#release-validation-policy).

**Released and verified:** [v2.9.7](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.7) at `6e0523afe25e037a76e74c4488ae7110a3fdc35f` ([PR #178](https://github.com/hptbee/b3_Harness/pull/178)); annotated tag and reviewed merge tree verified, native post-merge check PASS. Windows native 846/846, Linux 861/861, separate exact-SHA release proofs PASS; Rust 1.75 library 226/226 Windows and 230/230 Linux; Node 22/24 grader 82/82 and extensions 25/25 each on both platforms. Effective gates Windows 58/58, Linux 111/111 after narrow host-warning correction; initial failure retained. Official stable Windows x64 EXE and SHA256SUMS only; Linux/macOS source builds. Actual post-publication remote checksum, fresh install, upgrade, rollback, re-upgrade and Latest checks 61/61; anonymous download checks 6/6. Hosted Actions disabled/DEFERRED_BY_OWNER; representative live IDE workflows OPTIONAL / NOT_VERIFIED. macOS NOT_VERIFIED, actual execution DEFERRED_BY_OWNER for this release only; no change to general policy or stronger hosted publication contract.

**Historical governance disposition:** The active legacy ledger remained 7/12, CAPACITY_INELIGIBLE and native MERGE_BLOCKED; the owner explicitly declined migration and approved a [one-time exact-PR exception](https://github.com/hptbee/b3_Harness/pull/178#issuecomment-8172543103). Independent static review and technical verification remained separate from formal ledger acceptance. No ledger reset, cap change, native LEDGER_GATE_PASS or MERGE_AUTHORIZED claim; the exception expired with this campaign. Future campaigns retain normal governance.

## [2.9.6] - Quality, Review Effectiveness & Host Integration (`2026-12-27`)

Strengthens quality-evaluation evidence, focused workflow guidance and contract tests. No new production runtime behavior, CLI roles/commands/flags, schema, Cargo dependencies or MSRV change (Rust 1.75 retained). Static always-on context remains 13,567 B, zero warnings; runtime tokens UNKNOWN.

- **Quality and review guidance:** Clarified mandatory small-scope review-ledger initialization, evidence and final gates (#138); preserved risk-triggered debug specialist/independent-review obligations (#140); added bounded L2 acceptance-criteria/perspective/behavioral-coverage handoff and L3 Parent reconciliation (#141). Added focused structural and existing behavioral contract checks without changing native risk, receipt, freshness, convergence or budget enforcement.
- **Command parity and authorization:** Expanded exact command/command-skill body parity coverage from six to twelve matching pairs, preserving intentional Ship and Review Loop exceptions and separate discovery metadata (#143). Clarified research-ship's expected-HEAD pin through authorized merge and post-merge verification, preserving existing policy/approval checks and legacy unpinned-query compatibility (#139).
- **Evaluation:** Hardened paired-pilot manifest, exact execution-observation and replay validation (#131, #149, #151, #152, #153): strict arm identities and minimum positional variation, unique canonical required cases, exact source identity, unexpected failure rejection, independent narrow observations, symmetric terminal/per-file summaries and exit consistency; documented audit, preregistration, first-pass/build-method witnesses and integrated pilot limitations (#129, #130, #132, #133, #144). Public deterministic controls passed and six historical reviewer-only pairs tied on the locked seeded outcomes; supplemental findings are separately classified. Blind matched trial blocked by unverified enforced isolation; first-pass acceptance, lifecycle rounds, escapes and quality effectiveness remain UNKNOWN; no causal speed, quality, or cost improvement claimed.
- **Maintenance and host characterization:** Recorded targeted Windows/native and provider-free authorization evidence (#134), bounded config/ledger prototype comparisons (#135), and expected-head promotion plan (#136). Kept existing runtime architecture. Historical v2.9.5-T005 cache optimization rejected as-is/deferred after failed observation/freshness equivalence despite stable-input speed benefit; historical v2.9.5-T004 remains deferred to v2.9.7+ (#137). No performance candidate shipped.
- **Installation and release scope:** Windows x64 prebuilt; Linux/macOS build from a fresh isolated pinned release checkout, with dirty-source checks and no unsupported binary claim (#153). Checksummed bootstrap, upgrade and rollback retain existing contracts. Remote GitHub Actions remains DEFERRED_BY_OWNER; actual IDE runtime, live hook activation, provider billing/model/effort, and Linux/macOS runtime execution remain NOT_VERIFIED/UNKNOWN. No new migration behavior.

## [2.9.5] — Adaptive Execution, Ledger Hash Reuse & Review Capacity Guidance (`2026-12-27`)

Adds snapshot-local full-scope hash reuse in the review ledger, a `clippy::collapsible-if` maintenance cleanup, clarified adaptive route-ownership guidance, explicit review-budget accounting documentation, and `v2.9.5` research closure records across `#116`–`#119` and `#122`–`#127`, without adding Cargo dependencies, new runtime roles, CLI commands/flags, or schema changes (`always_on_total: 13,567 B`, `0 B` vs `2.9.4`, `0` warnings; static file bytes only, `runtime_tokens=UNKNOWN`, live host runs `NOT_VERIFIED`).

- **Runtime behavior (`#123`, `T001`; `src/guard/ledger.rs`, `tests/review_convergence_acceptance.rs`):**
  - Added `lazy_full_scope_hash` to reuse identical full-scope tree hashes within the same immutable `RepoTreeSnapshot` across repeated specialist/rationale checks in `validate_ledger_specialist_hashes`, `invoke_review_ledger_check_inner`, `check_ledger_effective_run_gates`, and `run`, preserving independent evidence hashes, stale/drift detection, cross-unit checks, and final-review checks.
  - Added unit and acceptance regression coverage (`v295_same_snapshot_full_scope_hash_computed_once`, `v295_ledger_full_scope_hash_parity_and_stale_controls`). No lifecycle-wide speedup percentage is claimed.
- **Internal maintenance (`#127`, `F11`; `src/guard/ledger.rs`):**
  - Collapsed a nested `if` conditional at `src/guard/ledger.rs:5299` (semantics-preserving) to satisfy pinned Rust `1.100.0` `clippy::collapsible-if` under `-D warnings` without lint suppression.
- **Workflow guidance (`#124`, `T002`; `workflows/ship.md`, `workflows/references/dispatch-naming.md`, `skills/engineering/{planning,problem-solving}/SKILL.md`, `docs/ship-and-review-guide.md`, `tests/eval_contracts.rs`):**
  - Clarified Parent/Standalone route ownership, authorized brief reuse, route freshness across resume/drift, and `--inherit` capability boundaries without expanding always-on context. Live third-party host model/effort behavior remains host-dependent and `NOT_VERIFIED`.
- **Documentation improvements (`#125`, `T014`; `docs/configuration.md`, `review-loop/{spec,hierarchical}.md`):**
  - Clarified review-budget charge accounting vs rounds/records, monotonic consumed charges, exact-cap/exhaustion semantics, and manual capacity planning (`R = U + C + F` fresh lower bound and resumed slack). Strictly documentation-only; no runtime budget redesign.
- **Documentation & deferred research records (`#116`, `#117`, `#118`, `#119`, `#122`, `#126`):**
  - `#116`: Added the `v2.9.4` descriptive Antigravity smoke-pilot report (`research/validation/v2-9-4-antigravity-pilot-results.md`, `research/validation/README.md`, `README.md`, `docs/evaluation.md`), explicitly documenting limitations (`runtime_tokens=UNKNOWN`, incomplete lifecycle).
  - `#118`, `#119`: Improved `README.md` project discoverability and added the official website link (`hptbee.github.io/b3_Harness`).
  - `#117`, `#122`: Refined the post-`v2.9.4` / `v3.0` validation roadmap and core maintainability track (`docs/roadmap.md`, `research/decisions/README.md`, `decision-026`, `decision-027`).
  - `#126`: Closed `v2.9.5` research decisions (`docs/roadmap.md`, `research/decisions/README.md`, `decision-028`): **none** of the experimental `T004`/`T005` patches are shipped in `v2.9.5` (both remain conditional/deferred outside `v2.9.5`); `T013` is closed as intentional compatibility and layered enforcement; `T003`, `T006`–`T012`, and optional native `T014` runtime advisory remain deferred.
- **Compatibility & migration:**
  - No intentional breaking changes to `v2.9.4` CLI contracts, TOML configuration/policy, `b3-*-v1` state/receipts/ledgers, or host adapter contracts; Rust `1.75` MSRV is retained and no migration steps are expected.
  - Verified via deterministic native CLI/contract suites, local Windows validation (pinned Rust `1.100.0` and Windows MSRV `1.75.0`), and 4-host adapter dry-runs (`Cursor`, `Codex`, `Claude Code`, `Antigravity`); live host runtime behavior across all 4 hosts and Linux/macOS runtime execution remain `NOT_VERIFIED`, and remote CI is `DEFERRED_BY_OWNER` (GitHub Actions intentionally disabled).

## [2.9.4] — Pre-v3.0 Integration Hardening (`2026-12-24`)

Applies pre-v3.0 integration hardening across core guards, workflows, host adapters, CI, and context efficiency in `#115` and aligns the `R3-2` inline cross-run reuse regression test with `#115`'s first-hop reuse freshness guard, without adding Cargo dependencies, new runtime roles, or always-on context bytes (`always_on_total: 13,567 B`, `0 B` vs `2.9.3`, `0` warnings; static file bytes only, `runtime_tokens=UNKNOWN`, live host runs `NOT_VERIFIED`).

- **Pre-v3.0 integration hardening (`#115`; `src/{context,fs}.rs`, `src/guard/{cache,ledger,packets,runs,verify,wave}.rs`, `src/hook/install.rs`, `.github/workflows/{ci,release}.yml`, `adapters/`, `agents/`, `commands/`, `skills/`, `workflows/`, `docs/`, `tests/`):**
  - Hardened verification (including first-hop reuse read freshness), wave admission, context resolution, cache reuse, ledger state, and hook installation boundaries, backed by expanded tests in `tests/{adapters_and_hosts,bootstrap_lifecycle,eval_contracts,plan_intelligence,run_intelligence}.rs` and `tests/fixtures/v292/paired-pilot/`.
  - Updated CI/release workflows, agent/skill/command guidance, and documentation (`docs/{ci-architecture,configuration,context-routing,engineering-philosophy,evaluation,hooks,roadmap}.md`).
- **Regression test alignment (`tests/reliability/sequence_model.rs`):**
  - Updated `v293_prb_review_security_hardening_regressions` (`R3-2` follow-up) to create the pre-mutation inline cross-run reuse receipt before mutating `src/dep.txt`, keep the `run-check` invalidation check, and explicitly verify `#115`'s post-mutation first-hop reuse fallback (`VERIFY_PASS`, not `VERIFY_REUSED`).

## [2.9.3] — Core Reliability, Typed Lifecycle, Parse-Once & Doc Alignment (`2026-12-24`)

Consolidates deterministic reliability testing, unified evidence/dispatch identity, minimal sufficient change guidance, centralized typed lifecycle transitions, canonical contract serialization, parse-once hot paths, and v3.0 documentation alignment across `#108`–`#114` without adding Cargo dependencies, new runtime roles, or always-on context bytes (`always_on_total: 13,567 B`, `-21 B` vs `2.9.2`, `0` warnings; static file bytes only, `runtime_tokens=UNKNOWN`, live host runs `NOT_VERIFIED`).

- **Reliability test foundation (`#108`; `tests/reliability/{parser_roundtrips,sequence_model,concurrency_and_sensitivity}.rs`, `tests/common/prop.rs`, `tests/{guard_security_and_behavior,plan_intelligence,run_intelligence,eval_contracts}.rs`):**
  - Added seeded property/roundtrip, state-machine sequence, and concurrency/sensitivity regression suites mounted inside existing integration binaries.
- **Unified evidence lifecycle & dispatch attempt identity (`#109`; `src/guard/{runs,verify,paths,packets,fingerprint}.rs`, `src/{cli,lib}.rs`, `workflows/{ship,research-ship}.md`, `workflows/references/{ship,research-ship}-resume.md`, `tests/`):**
  - Unified worker evidence lifecycle and explicit dispatch attempt identity across `run-dispatch`, `run-check`, verification reuse, and resume paths.
- **Minimal sufficient change guidance (`#110`; `rules/engineering-principles.md`, `agents/`, `skills/engineering/`, `review-loop/`, `evals/`, `tests/eval_contracts.rs`):**
  - Consolidated minimal sufficient change guidance without weakening correctness, security, or boundary validation, backed by 6 new eval fixtures.
- **Centralized typed lifecycle transitions & canonical contracts (`#111`, `#112`; `src/guard/{ledger,merge_policy,packets,paths,plan,precommit,runs,verify,worktree}.rs`, `src/hook/dispatch.rs`, `tests/reliability/`):**
  - Centralized typed lifecycle state transitions and unified canonical contract parsing/serialization across plans, packets, ledgers, and dispatch records.
- **Core simplification, parse-once evaluation & subprocess deduplication (`#114`; `src/guard/{fingerprint,freshness,packets,paths,plan,runs,verify}.rs`, `tests/reliability/sequence_model.rs`):**
  - Eliminated redundant parsing and subprocess invocations on `plan`, `runs`, `verify`, `paths`, and `freshness` hot paths while preserving recovery and ownership invariants.
- **Human-facing documentation simplification & v3.0 roadmap alignment (`#113`; `README.md`, `docs/{ci-architecture,evaluation,roadmap,system-lifecycle}.md`, `knowledge/README.md`):**
  - Reduced human-facing documentation by `-17,072 B` (`-115 L`), fixed stale subagent/fixture counts (`6` roles, `473` eval fixtures, `13` integration binaries), and aligned `docs/roadmap.md` to post-PR A–D milestones toward `v3.0 Stable`.

## [2.9.2] — Implementation Quality Before Review & Domain Skill Effectiveness (`2026-12-22`)

Adds required-case verification proofs (`--required-case` / `b3-test-results-v1` / `node-test-events`), the unified Build method, paired pilot fixtures, and sharper frontend/backend/Three.js domain skills with tighter activation precision across `#106`–`#107` without adding Cargo dependencies, new runtime roles, or always-on context bytes (`always_on_total: 13,588 B`, `-48 B` vs `2.9.1`, `0` warnings; static file bytes only, `runtime_tokens=UNKNOWN`, live host runs `NOT_VERIFIED`).

- **Implementation quality before review (`#106`; `src/guard/{test_proof,verify,precommit,runs,plan,packets,fingerprint,mod}.rs`, `src/{cli,lib}.rs`, `agents/b3-fixer.md`, `skills/engineering/{problem-solving,testing-strategy,verification,debugging,refactoring}/`, `workflows/{ship,research-ship,feature-implementation}.md`, `tests/{guard_security_and_behavior,plan_intelligence,adapters_and_hosts,eval_contracts}.rs`, `tests/fixtures/v292/`, `research/validation/v2-9-2-implementation-quality.md`):**
  - Added deterministic required-case verification proof engine (`src/guard/test_proof.rs`) supporting portable `b3-test-results-v1` and native Node `node-test-events` with strict file/suite/target disambiguation, skip/TODO/empty-selection/truncation/unsupported-format rejection (`VERIFY_CASE_UNPROVEN`), required-case scope freshness, and `--ignore-dirty-paths` non-exclusion across `verify-run`, `verify-check`, reuse, `precommit`, and `run-check`.
  - Consolidated one Build method (`skills/engineering/problem-solving/references/build-method.md`) preserving `XS`/`S` `LOW` fast path and deferring optional `b3-implementer` role.
  - Added end-to-end 3-stage regression replay fixtures (`ui-selector-race`, `sqlite-order-tx`), the 12-task `paired-pilot` manifest + out-of-worker `grade.mjs` (incl. 3-snapshot `--run-dir` summary), and `6` workflow eval fixtures.
- **Domain skill effectiveness, activation precision & context efficiency (`#107`; `skills/frontend/{accessibility,react-components,react-performance,typescript-contracts}/`, `skills/backend/{api-design,nodejs-runtime}/`, `skills/threejs/threejs/`, `skills/README.md`, `evals/`, `tests/eval_contracts.rs`, `research/sources/v2-9-2-domain-skill-sources.md`, `research/validation/v2-9-2-domain-skill-effectiveness.md`):**
  - Sharpened Node.js LTS `--permission` / 6-state HTTP streaming lifecycle & `SIGTERM` drain guidance, `api-design` big-int / ProblemDetails redaction, WCAG 2.2 AA vs AAA motion guidance, React async/effect & compiler guidance, TypeScript runtime/falsy wire boundaries, and Three.js/R3F shared `useGLTF` vs exclusive GPU disposal & clamped-delta guidance.
  - Added `25` domain skill eval fixtures (incl. `near-miss` controls), CommonMark backtick-aware relative Markdown link validation across `skills/**`, and deterministic + live Node.js behavioral defect discriminators (`D-1`–`D-7`).

## [2.9.1] — Implementation Quality, Adaptive Planner & Pre-Review Defect Prevention (`2026-12-22`)

Adds adaptive read-only `b3-planner`, goal-backward plan/contract validation, symmetric dispatch read/write overlap checks, completed-task input freshness anchoring, and the v2.9–v3.0 roadmap update across `#104`–`#105` without adding Cargo dependencies or growing always-on context (`always_on_total: 13,636 B`, `-22 B` vs `2.9.0`, `0` warnings; static file bytes only, `runtime_tokens=UNKNOWN`, live host runs `NOT_VERIFIED`).

- **Implementation quality, adaptive planner & pre-review defect prevention (`#104`; `agents/b3-planner.md`, `skills/engineering/{planning,problem-solving,specification-engineering,testing-strategy}/`, `src/guard/{plan,runs,packets,paths,verify}.rs`, `src/{config,context,fs}.rs`, `tests/{plan_intelligence,run_intelligence,adapters_and_hosts,config_and_routing,eval_contracts}.rs`, `research/validation/v2-9-1-implementation-quality.md`):**
  - Added read-only `b3-planner` role materialized across host adapters (`agents_roles_total: 10,103 B` on-demand, cap `10,800 B`), keeping `XS`/`S` `LOW` fast path untouched (`0` extra planner dispatches or mandatory spec files).
  - Hardened structured `Produces:` / `Consumes:` contract parsing (depth-aware CSV/semicolon splitting, UTF-8-safe task-ref colon collapsing, valid spaced and framework route paths), DAG traceability/readiness validation, and invalidation propagation.
  - Enforced symmetric effective read-input overlap checks (`collect_effective_task_read_inputs` + `load_optional_dispatch_context` fail-closed on symlink/oversize/invalid UTF-8 and invalid task IDs) across `reconcile_reservations`, `reconcile_dag_and_blockers`, and `run_dispatch`, and anchored completed/output-ready/integrated input freshness to the earlier ancestor of `task_base` and matching exited `completed` `.dispatch` `base_sha`.
  - Added `pr104` / `v291_` regression coverage and eval fixtures (`evals/agents/b3-planner/`, `evals/workflows/ship/`).
- **Roadmap update (`#105`; `docs/roadmap.md`):**
  - Mapped first-pass quality, core reliability, and validation milestones through `v3.0`.

## [2.9.0] — Review Effectiveness, Audit Remediation & Evidence Ownership (`2026-12-21`)

Strengthens first-pass defect discovery, root-cause and sibling remediation, deterministic review/readiness enforcement, worker evidence ownership, and baseline audit remediation across `#99`–`#103` without adding Cargo dependencies, new top-level commands, or always-on context bytes (`always_on_total: 13,658 B`, `0` warnings; static file bytes only, `runtime_tokens=UNKNOWN`, live host runs `NOT_VERIFIED`).

- **Review effectiveness & deterministic enforcement (`#103`; `skills/engineering/code-review/references/review-quality.md`, `agents/b3-{reviewer,fixer}.md`, `review-loop/`, `commands/b3-{review,review-loop,audit}.md`, `workflows/{ship,research-ship,feature-implementation}.md`, `src/guard/{ledger,runs,merge_policy,scope,inventory,precommit,plan}.rs`, `research/validation/v2-9-review-effectiveness.md`):**
  - Centralized shared review quality standards, adaptive perspectives, risk-driven behavioral coverage (`VERIFIED` / `INSPECTED` / `N_A` / `MISSING`), root-cause + sibling remediation, delta-first impact-driven re-review, and independent final review across `/b3-review`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, and `/b3-audit`.
  - Hardened `review-ledger`, `run-check`, and `merge-policy-check` to require positive review evidence, exact candidate/snapshot/target/base binding, independent final-review authorization before clearing shared blockers, risk-bearing noise-file specialist enforcement, explicit `cross_unit_status=BLOCKED` enforcement across Bugbot `off`/`auto`/`required`, and fail-closed `unit_tree_hash` invalidation across `none` transitions.
  - Added 10 reproducible review-effectiveness eval fixtures (`evals/`) and comprehensive regression tests (`tests/{review_convergence_acceptance,merge_policy_security,run_intelligence,eval_contracts}.rs`).
- **Worker evidence ownership, cross-run exclusivity & receipt freshness (`#102`; `src/guard/{runs,paths,verify,worktree,cache,packets}.rs`, `src/fs.rs`, `tests/{run_intelligence,state_home_worktrees}.rs`):**
  - Enforced worker-scoped evidence ownership, cross-run exclusivity locks, and receipt/spill-stream freshness checks across concurrent runs and worktrees.
- **Baseline audit remediation (`#99`, `#100`, `#101`):**
  - Recorded the v2.8.1 baseline audit findings and regression matrix (`#99`), remediated R01–R15 (`#100`), and completed the 55-item audit backlog remediation including `H01`, `M12`, `M13`, and `SR-04` (`#101`).

## [2.8.1] — Daily Command Optimization & Evidence Reuse (`2026-12-19`)

Eliminates redundant verification-scope passes, aligns daily command contracts, hardens receipt ownership/case-collision guards, and indexes evidence directories per inspection without adding dependencies, CLI commands, configuration fields, or always-on context bytes (`always_on_total: 13,658 B`, `0` warnings; static file bytes only, `runtime_tokens=UNKNOWN`, live host runs `NOT_VERIFIED`).

- **Eliminating redundant scope passes & command alignment (`src/guard/inventory.rs`, `commands/b3-{ship,research-ship,refactor}.md`, `adapters/command-skills/b3-{research-ship,refactor}/SKILL.md`, `skills/engineering/{code-review,verification}/SKILL.md`, `skills/engineering/pr-feedback/references/{thread-lifecycle,github-adapter}.md`, `review-loop/convergence.md`, `workflows/ship.md`, `workflows/references/{research-ship-resume,static-analysis}.md`):**
  - Reused `scope::recommend_verify_scope` in `review-inventory` so matching `review-inventory` or `diff-scope` can satisfy `--expected-scope` without redundant diff passes.
  - Aligned `b3-research-ship` resume order (read-only `run-check` before `resolve-run --set-current`), `b3-review` read-only state boundaries, `b3-pr-resolve` `DUPLICATE` `fix_commit` path docs, `b3-ship` state ignore path, and `b3-refactor` reuse guidance.
- **Receipt ownership, case sensitivity & directory indexing (`src/guard/{plan,runs,paths,packets,verify}.rs`, `tests/run_intelligence.rs`):**
  - Enforced canonical research output stages (`C..=K`) via `plan::canonical_research_output_stage` and exact `file_name()` namespace checks.
  - Enforced exact case-sensitive task identity, `FULL`→`full` / `BATCH`→`batch` scope checks, bounded non-link `parse_receipt_kv` ownership checks (`check_dest_receipt_task_id`) before reuse/overwrite/publication, and fail-closed `check_case_collision_with_mode` on both `full_log` and `full_receipt`.
  - Replaced repeated `evidence/` directory scans with a per-inspection in-memory `EvidenceDirIndex` (exact `{tid}.verify` → `{tid}.receipt` fallback priority; see [`research/validation/v2-8-1-daily-command-optimization.md`](research/validation/v2-8-1-daily-command-optimization.md) for matched Windows timings).

## [2.8.0] — Intelligent Orchestration (`2026-12-19`)

Aligns wave admission, configured concurrency ceilings, and worker dispatch reservations without adding dependencies, CLI commands, configuration fields, or state formats (`always_on_total: 13,658 B`, `0` warnings; static file bytes only, `runtime_tokens=UNKNOWN`, live Cursor orchestration/Bugbot `NOT_VERIFIED`).

- **Wave admission & dispatch reservations (`src/guard/{wave,runs,paths,plan}.rs`, `tests/{run_intelligence,guard_security_and_behavior}.rs`):**
  - Initial `check-wave` partitions emit `admitted_tasks` and `deferred_tasks` directly while preserving literal task ID `none` distinction and future preview rows.
  - Enforced configured `serial` mode and numeric concurrency caps consistently across wave previews and `run-dispatch` reserve-time checks under the existing dispatch lock (rechecking capacity after config changes; unconfirmed failures retain the slot until confirmed exit).
  - Hardened recovery admission to reject unresolved progress and active-table ownership conflicts, count mirrored active records once, and return exit `2` with a singleton candidate on conflict-only initial partitions.
  - Added regression coverage for shared mutable fixtures across disjoint source edits (`wave_serializes_writers_that_share_a_mutable_fixture`).
- **Docs & validation (`workflows/references/{dispatch-naming,ship-resume,research-ship-resume,ship-templates}.md`, `workflows/{ship,research-ship}.md`, `research/validation/v2-8-intelligent-orchestration.md`):**
  - Documented the aligned admission/reservation contract and recorded static measurements and coverage in [`research/validation/v2-8-intelligent-orchestration.md`](research/validation/v2-8-intelligent-orchestration.md).

## [2.7.0] — Context Efficiency, Safe Cache Reuse & Session Recovery (`2026-12-19`)

Improves context efficiency, safe context-cache reuse, oversized log handling/redaction, and interrupted-session recovery without adding dependencies, CLI commands, configuration fields, or always-on context bytes (`always_on_total: 13,658 B`, `0` warnings; static file bytes only, `runtime_tokens=UNKNOWN`, GitHub Actions disabled/not executed).

- **Context efficiency (`src/context.rs`):** Memoized directory-level instruction resolution in `b3 context resolve`, added pure-FS zero-Git `compute_instructions_fingerprint` (2 MiB file bound + symlink/reparse rejection), and enforced `test_no_reparse_segments` across `b3 context measure --strict`.
- **Safe context-cache reuse (`src/guard/cache.rs`):** Added backward-compatible optional `worktree_id`, `instructions_hash`, and `manifest_hash` keys to `b3-context-v1`, aligned fail-closed `scope_paths_mismatch` across standalone `check` and `--reuse-from`, added per-component `reusable_sources` attribution on `CONTEXT_REUSE_MISS`, and propagated `merge_base_is_ancestor` errors fail-closed.
- **Session continuity & compaction resilience (`src/guard/{plan,runs,packets}.rs`):** Preserved accepted `decisions`, `plan_fingerprint`, unindexed `REQ_U*`/`INV_U*`, remaining acceptance criteria, `unproven_work`, and open findings (unified `FindingStatus` preserving nested open/reopened/unresolved items while ignoring incidental text in descriptive metadata bullets) across JSON and compact `--resume-packet`. Expanded adaptive trimming to 4 slots (`log_excerpts` → `completed_ids` → `evidence_attention` → `open_findings`).
- **Oversized log recovery & streaming redaction (`src/guard/verify.rs`):** Added bounded 64 KiB head + 64 KiB tail streaming excerpts for logs >2 MiB (LF, CRLF, and no-newline) with constant-memory PEM state scanning and 4 KiB pre-truncation redaction covering URL userinfo credentials cut before `@` and mid-file seek boundaries.
- **On-demand docs (`workflows/references/{context-routing,ship-resume,research-ship-resume}.md`):** Documented short-task zero-memory-overhead rules, host-neutral compaction fallback, and exact resume trimming priority while recovering static context budget headroom (`ship_refs_load: 5,944 B`, `research_ship_refs: 11,879 B`).

## [2.6.0] — Adaptive Autonomy & Instruction Simplification (`2026-12-18`)

- Match guidance to task scope and uncertainty using the existing `inline`, `notes` and `detailed` modes.
- Give standalone commands clear outcomes and stop conditions. Let agents choose diagnostics and review order within the existing gates.
- Require matching inventory and independent unit coverage for large standalone reviews. Keep implementation review risk-based, select debugging and refactoring methods in Ship, and reuse ready plans before loading full planning guidance.
- Record static measurements and observed Codex delegation in the [validation record](research/validation/v2-6-adaptive-autonomy.md).

## [2.5.1] — Correctness, Fast-Path Optimization & Release Hardening (`2026-12-18`)

Focused stabilization patch before v2.6 preserving `always_on_total` (`13,779 B`, `0` warnings; `ship_core_load: 9,304 B` [`ship.md=8,395 B`], `review_loop_op: 8,279 B`, `standalone_rev_all: 8,930 B`, `max_skill_file: 3,986 B` — static file bytes only; `runtime_tokens=UNKNOWN`, `LIVE_CURSOR_NOT_VERIFIED`, GitHub Actions quota-disabled).

- **Fast-path Bugbot decoupling (`workflows/{ship,feature-implementation}.md`, `skills/engineering/problem-solving/SKILL.md`, `adapters/cursor/README.md`, `tests/review_convergence_acceptance.rs`, `tests/eval_contracts.rs`):**
  - Decoupled `XS`/`S` low-risk inline fast-path eligibility from `review.bugbot="off"`: eligible fast-path tasks now work across `off` (zero Bugbot overhead), `auto` (on-demand `convergence.md` §5 with native dispatch when available and graceful fallback), and `required` (mandatory fresh Bugbot ledger evidence, fail-closed), while adding `/b3-implement` to the Cursor personal-rule handoff list to avoid duplicate dispatch.
- **Strict duplicate-key JSON parsing (`src/json.rs`, `src/hook/{event,install}.rs`, `src/pr/{verify,github,state}.rs`, `src/adapters/antigravity.rs`, `tests/{hook_integration,merge_policy_security}.rs`):**
  - Added `parse_json_strict` rejecting duplicate object keys at any nesting depth and wired it into trusted decision boundaries (`b3 hook run`, `b3 pr verify`/`resolve`/`state`, hook config manifests, and Antigravity manifest parsing) to prevent parser-differential bypasses.
- **Release pipeline hardening (`.github/workflows/{release,ci}.yml`, `scripts/ci-preflight.{ps1,sh}`, `docs/ci-architecture.md`, `tests/eval_contracts.rs`):**
  - Pinned all GitHub Actions (`checkout`, `cache`, `upload-artifact`, `download-artifact`) to verified immutable 40-char commit SHAs.
  - Added `verify-release` in `release.yml` (reusing a passing `CI` run on exact `GITHUB_SHA` or running `cargo fmt --all -- --check`, strict `clippy`, `b3 context measure --strict`, and `cargo test --locked`) and gated `publish` on `needs: [verify-release, package]`.
  - Added SHA-bound `-ReleaseProof`/`-VerifyReleaseProof` (`--release-proof`/`--verify-release-proof`) support in `scripts/ci-preflight.{ps1,sh}` for offline/local verification while GitHub Actions is quota-disabled.
- **Documentation & measurement accuracy (`CHANGELOG.md`, `docs/roadmap.md`, `docs/system-lifecycle.md`, `docs/ci-architecture.md`):**
  - Corrected v2.5.0 static byte figures (`ship.md`: `8,124 B`, `ship_core_load`: `9,033 B`), removed duplicated volatile byte numbers from `docs/roadmap.md`, and updated stale maturity entries in `docs/system-lifecycle.md`.

## [2.5.0] — Simplification, Optimization & Cleanup (`2026-12-18`)

Simplifies everyday command/workflow execution paths, aligns verification scope with actual change impact, hardens unchanged-code unmasking and unchanged-target reuse in the review loop, and removes duplicated coordination resolution without adding commands, agents, hooks, Cargo dependencies, or always-on bytes (`always_on_total` stays `13,779 B`, `0` warnings). Live Cursor execution (`LIVE_CURSOR_NOT_VERIFIED`), GitHub Actions CI (quota-disabled), and runtime token/latency telemetry (`UNKNOWN`) remain outside local offline verification.

- **Verification scope & freshness accuracy (`src/guard/scope.rs`, `src/guard/verify.rs`, `tests/native_core_behaviors.rs`):**
  - Added `is_behavioral_instruction_path` and `is_ordinary_doc_or_asset_path` in `recommend_verify_scope_with_delta`: ordinary docs/assets remain `scoped` (`docs_or_tests_only`) across the `800`/`801`-line boundary (`M` and `L`), while 1-line edits to behavioral harness/reviewer instructions (`AGENTS.md`, `AGENTS.override.md`, `CLAUDE.md`, `CLAUDE.local.md`, `GEMINI.md`, `GEMINI.override.md`, `copilot-instructions.md`, `.mdc`, `.instructions.md`, `rules/`, `commands/`, `agents/`, `workflows/`, `review-loop/`, `skills/`, `.cursor/`, `.claude/`, `.codex/`, `.gemini/`, `.b3/`) escalate to `full` (`instruction_contract_change`).
  - Added `.github/workflows/*.{yml,yaml}` and `.b3/{config.toml,policy.toml,home,hooks/*}` to `is_dependency_or_config_manifest` with recursive `manifest_git_pathspecs` (`**/.github/workflows/**/*.{yml,yaml}`, `**/.b3/hooks/**`) plus opaque SHA-256 hashing of gitignored `.b3/config.toml` in tree fingerprints (without tracking user files or leaking private values) so CI/config/hook edits force `full` verification (`manifest_or_config_change`) and invalidate stale receipts.
- **Review-loop optimization (`review-loop/{convergence,strategy}.md`, `agents/b3-reviewer.md`, `src/guard/ledger.rs`, `tests/review_convergence_acceptance.rs`):**
  - Clarified targeted read-only inspection of unchanged callers/invariants when an earlier fix unmasks a pre-existing defect (`Origin=preexisting_before_pr`, `Discovery=unmasked_by_prior_fix`, distinct from `introduced_by_fix`) without unbounded full-repo audits, and reinforced zero redundant reviews of unchanged verified targets while preserving optional Bugbot (`off`/`auto`/`required`).
  - Extracted `resolve_bugbot_coord_base_dir` + `ensure_safe_coord_parent_dir` in `src/guard/ledger.rs` preserving 5-level `evidence` ancestor compatibility and fail-closed symlink/reparse validation.
- **Guidance simplification & fast-path safety (`workflows/{ship,feature-implementation}.md`, `workflows/references/static-analysis.md`, `skills/engineering/{problem-solving,verification}/SKILL.md`, `commands/b3-{implement,ship,review,review-loop,verify}.md`, `adapters/command-skills/b3-{implement,ship,review,review-loop,verify}/SKILL.md`):**
  - Added an `XS`/`S` low-risk single-file fast-path skipping heavy optional reference loads while running `diff-scope` + `mechanical-check` before accepting verification evidence (`recommended_verify_scope=full` escalates to `FULL` independently of size/risk), preserving self-contained `B3_HOME` resolution across product/global/harness installs, and trimming redundant prose (static file bytes: `ship_core_load`: `10,562 B -> 9,033 B`, `ship.md`: `9,467 B -> 8,124 B`, `standalone_rev_all`: `9,277 B -> 8,930 B`, `review_loop_op`: `8,615 B -> 8,279 B`; `runtime_tokens=UNKNOWN`).
- **Release metadata & docs (`Cargo.toml`, `Cargo.lock`, `README.md`, `docs/roadmap.md`):**
  - Bumped crate version to `2.5.0` and synchronized `README.md`, `docs/roadmap.md`, `CHANGELOG.md`, and `static-analysis.md`.

## [2.4.5] — Review Intelligence & Convergence (`#91`, 2026-12-17)

Improves review coverage, analytical finding lineage, root-cause expansion, convergence control, and optional native Bugbot integration without increasing always-on context (`13,779 B`, `0` warnings) or adding commands, agents, Cargo dependencies, or Git hooks. Live Cursor Bugbot execution and cross-host runtime telemetry remain `NOT_VERIFIED` / `UNKNOWN`.

- **Fail-closed optional `[review] bugbot` config, pre-dispatch identity & readiness gates (`src/config.rs`, `src/cli.rs`, `src/lib.rs`, `src/guard/{ledger,runs,paths,merge_policy}.rs`, `config/config.example.toml`, `docs/configuration.md`):**
  - Supports `"off"` (default, zero Bugbot dispatch/probing/ledger keys/budget impact), `"auto"` (native Bugbot with graceful B3 fallback and honest status/stale/partial reporting), and `"required"` (enforces pre-dispatch `bugbot_dispatch_id`, `--bugbot-scope` fidelity, single full-PR dispatch reuse, authoritative `review-loop/active-ledger` + `<slug>/ledger.md` discovery in `run-check`, and readiness blocking in `merge-policy-check` even with `auto_merge=disabled` or `--review-status PASS`).
  - Unknown `review.bugbot` values and malformed/symlinked/tracked `config.toml` layers fail closed without silent fallback (`CONFIG_INVALID`/`CONFIG_FAIL` exit `1` in `config get`/`set`/`validate`; `LEDGER_FAIL`/`LEDGER_BLOCKED` exit `2` in `review-ledger`; `MERGE_BLOCKED` exit `1` in `merge-policy-check`).
  - Tracks unresolved findings separately for each ledger sharing a snapshot. Reusing a result preserves other ledgers’ blockers, and changing snapshots within the same review cannot reset the Bugbot budget.
- **Review intelligence & convergence contracts (`review-loop/convergence.md`, `review-loop/{spec,strategy,hierarchical}.md`, `workflows/{ship,research-ship}.md`, `workflows/references/dispatch-naming.md`, `skills/engineering/code-review/SKILL.md`, `skills/engineering/pr-feedback/references/thread-lifecycle.md`, `agents/{b3-reviewer,b3-fixer}.md`):**
  - Establishes immutable `S0` snapshots, explicit scope accounting (distinguishing reviewed vs justified skip vs truncated/incomplete), 4-axis analytical finding distinction (`Origin`, `Discovery`, `Relationship`, `Evidence`) without inferencing origin from discovery order, invariant-first root-cause expansion + batch fixing, non-linear trajectory breakers, and cross-stage review reuse without `HEAD`-only staleness bugs.
- **Cross-host & Cursor migration guidance (`adapters/cursor/README.md`, `adapters/README.md`):**
  - Documents personal Cursor Bugbot rule migration to prevent double dispatch without mutating user-owned config, plus a minimal live Cursor acceptance procedure.
- **Acceptance & regression suite (`tests/review_convergence_acceptance.rs`, `tests/config_and_routing.rs`, `tests/eval_contracts.rs`, `.github/workflows/ci.yml`):**
  - Combines real `b3` CLI integration checks (`A01`–`A08`, `B03`–`B06`/`B08`, `F01`–`F08`, `H01`–`H08` CLI/contract gates), `off`/`auto`/`required` config & ledger enforcement, offline replay (`C`/`D`/`E`/`G`/`I` including the mandatory 15-bug / 13-round replay + 6 control variants), and v2.4.5 budget/hygiene contracts.

## [2.4.1] — Full-System Stabilization & Regression Audit (`#87`, `99d52f1`)

Stabilization, security hardening, and simplification release across the entire B3 Harness repository (zero new features, commands, skills, or Cargo dependencies; `always_on_total` unchanged at `13,779 B`, `0` warnings).

### Security & Guard Hardening
- **Review ledger & merge policy (`src/guard/{ledger,merge_policy,scope,mechanical,symbol,inventory}.rs`):**
  - Case-insensitive unresolved finding tag detection in `review-ledger` (`A1`).
  - Block 0-unit `LEDGER_GATE_PASS` on `HIGH`/`CRITICAL` diffs and enforce non-CRITICAL noise-contributed specialists (`A2`).
  - Prevent `merge-policy-check` from swallowing ledger errors or bypassing `require_review` (`A3`).
  - Enforce `git write-tree == git merge-tree --write-tree` in `pre-merge-commit` hook to block evil merges (`A4`).
  - Fail closed on untracked/tracked binary executable code (`auth_security`), handle non-UTF-8 untracked files losslessly, unify Git C-quoted diff header unescaping (`parse_git_diff_header_path`, stripping trailing `\t` delimiters before unquoting across `scope`, `mechanical`, `symbol`, and `hook/event`), and preserve lockfile delta visibility in `diff-scope --prev-sha` (`A5`–`A7`, `F07`).
  - Refresh `head_sha` and scope hashes on cross-unit `REVIEWED` updates, forbid `EXHAUSTED -> OK` budget reset, reject duplicate `unit_id` / non-positive `delta` / non-monotonic `seq`, and include staged deletions in `mass_delete` (`A8`–`A9`).
- **Run ownership, worktrees & packets (`src/guard/{runs,paths,packets,freshness,cache}.rs`):**
  - Case-fold `run_id` comparisons on Windows/macOS across pointer scanning, adoption, pruning, and write-target checks (`B1`).
  - Harden `run-check` attention & `CANDIDATE_READY` gating for unhealthy reservations, unproven non-claim evidence, and `PASS` runs with open findings or unexpected dirty paths (`B2`).
  - Tighten `extract_consumed_output_fs_path` to block NTFS ADS colon spoofing (`README:ads`) while preserving task-prefixed outputs (`B3`).
  - Enforce freshness on `isolated_unintegrated` tasks and verify integrated commit ancestry + post-commit scope stability (`B4`).
  - Use repo case-sensitivity in packet/freshness/cache path matching, tolerate lockless `NotFound` races in pointer scans, reject primary `wt_root` in `ISOLATED_WRITES` dispatch, and guard non-monotonic packet trimming (`B5`–`B10`).
- **Context resolution & measurement (`src/context.rs`):**
  - Enforce exact target case in thin `CLAUDE.md` bridge deduplication so `@agents.md` never deduplicates `AGENTS.md` (`D1`).
  - Normalize Windows 8.3 short paths and macOS `/private/{tmp,var}` prefixes in `strip_dir_prefix`, preserve repo-root-relative new/deleted paths from nested subdirs, and warn on symlinked/unreadable `rules/` or `agents/` files in `b3 context measure` (`D2`–`D5`).
- **Hooks & Git tripwires (`src/hook/{dispatch,event,install,mod}.rs`):**
  - Restrict linked-worktree write redirection strictly to unconstrained primary worktrees (`D6`).
  - Prevent Codex `apply_patch` hunk lines (e.g., SQL comments `--- ...`) from being misparsed as unified-diff paths (`D7`).
  - Harden `BeforeCommand` Git tripwires for unquoted Windows paths, short-option value clusters (`-m"init" --no-verify`), and `git push`/`git merge --no-verify` (`D8`).
  - Preserve co-located non-B3 user hooks during `Grouped` hook installation/upgrades and validate symlink ancestors in `resolve_project_root_dir` (`D9`–`D12`).
- **Core verification, FS/Git, process, config & TOML (`src/guard/verify.rs`, `src/{fs,git,process,config,cli,lib,toml_lite}.rs`):**
  - Wrap Windows `verify-run` commands in `try { ... } finally { ... }` (preventing early-`return` masking without breaking native stderr) and require a verified `pipefail`-capable POSIX shell (`-e -o pipefail -c`) on Unix, failing closed with `VERIFY_INFRA_FAIL` when unavailable (`C1`, `F02`).
  - Fail closed on reparse ancestors in `ensure_worktree_path_untracked`, expand Windows 8.3 aliases in `test_contained_repo_path` and `test_wave_path_contained`, and harden pure-FS Git dir verification against custom `core.worktree` while supporting verified submodules (`C2`–`C4`).
  - Auto-discover enclosing Git root from subdirs and fail closed on `--run-id`/`--namespace` outside a repo, fix Unix `HOME` > `USERPROFILE` precedence, reject drive-relative paths, prefer `git.exe` over `.cmd`/`.bat` shims, guard post-reap Unix `kill(-pid, 9)`, boundedly drain reader/writer threads across all error-return branches in `run_command_timed_with`, validate `--confirmed-model` control chars, fix `CAPABILITY_WARNING:` prefix & `--scope personal|project` help text, and reject bare `\r` in TOML (`C5`–`C10`, `F05`).
- **PR lifecycle, host adapters & bootstrap (`src/pr/{github,verify}.rs`, `src/adapters/{antigravity,product,sync,common}.rs`, `scripts/bootstrap-b3.sh`):**
  - Unblock `PR_POST_WRITE_UNVERIFIED` reconcile deadlock when `created_id` is null (`E1`).
  - Fail closed on GitHub's 3,000-file PR truncation limit, paginate >300-file commit lookups, share structured HTTP 404 detection, bind `issue_url` to exact `owner/repo` + PR number, validate `created_id` format, and verify inline comments using collision-free `(path, line, side, body)` tuple multisets (`E2`–`E5`, `E9`, `F04`).
  - Detect legacy `b3-ai-engineering` Antigravity plugin coexistence, enforce B3 link ownership on `install product --force` and `sync --force`, prune stale B3-owned product skill links, read `product_root/.b3/home`, and surface actionable stale-lock guidance in `bootstrap-b3.sh` (`E6`–`E9`).
- **CI & Docs:** Added Windows CI shard completeness contract test (`tests/eval_contracts.rs`) and reconciled CLI/doc references.

## [2.4.0] — Adaptive Execution & Context Intelligence (`#86`, `854036b`)

- Pure-FS 0-Git hierarchical directory-local instruction discovery & advisory path-derived skill hints (`b3 context resolve` + `run-check --packet`/`--resume-packet` integration).
- Adaptive verification scope recommendation (`diff-scope` `recommended_verify_scope` + `verify-run --reuse-from auto`) and lockfile/manifest delta integrity (`F01`–`F13`).
- 5-tier live-first code navigation, unified discovery-noise separation, and 8-scenario v2.4 evaluation corpus (`evals/workflows/context-intelligence/`).

## [2.3.2] — Invocation Model Inheritance & Context Hygiene (`#85`)

- Session-isolated `--inherit` model routing (`b3 config get --route ... --inherit` and `--run-id`/`--namespace` run context) with fail-closed static-pin conflict checks.
- Reconciled always-on static context baseline (`13,779 B`, `0` warnings).
