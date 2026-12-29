# v2.9.8 master plan — Reliability & Correctness Hotfix
- plan_id: v298-reliability-hotfix
- version: 9
- source: [Roadmap #182](https://github.com/hptbee/b3_Harness/pull/182) at `ae6927fe74deffe57dc6d99993fcf8aa9caa243c`

## Scope and authority

Owner authorized T001–T009 and F01–F04 on 2026-12-29. Current main is `ae6927fe74deffe57dc6d99993fcf8aa9caa243c`, tree `269b20beef64c2177b9adb4008a5ae9b43336d03`; use the dedicated `release/v2.9.8` branch. The historical [v2.9.7 release](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.7) is `6e0523afe25e037a76e74c4488ae7110a3fdc35f`, independently retain its raw outcomes from [PR #178](https://github.com/hptbee/b3_Harness/pull/178). The external whole-repository audit (2026-12-29, supplied by owner, section 3.1 and 5) is a set of leads, not acceptance evidence; classify without inventing missing raw cases. [Decision 030](../decisions/decision-030-post-v2-9-7-roadmap.md) and [roadmap](../../docs/roadmap.md#proposed-follow-up-milestones) define scope. No final merge, Ready transition, tag, publication or hosted workflow. One cumulative Draft PR to main; optional intermediate PRs target version branch only.

### Owner-approved final remediation (v8)

Owner confirmed the R01-R03 and V298-COMPAT-01 extension on 2026-12-29. Immutable predecessor fac20f4a05a0030139e2e32ddc18d5cee84edd40, main ae6927fe74deffe57dc6d99993fcf8aa9caa243c, candidate tree f819e28f90fd15ed169a79cfe58151252bcc4169. Prior Windows 864/864, six Linux 879/879 rows, MSRV, receipt and 6/12 ledger gate are historical evidence, not current evidence after changes. Reopen T002/T003/T005/T008/T009; native dependency/watch invalidation governs T006/T007 reacceptance, never discard completed historical evidence. T001/T004 retain fixed historical scope unless an actual dependency invalidates it. R01-R03 hypotheses require gated independent adjudication, exact native/disposable controls, RED/GREEN where reproduced, negative and unaffected positives; do not add production changes for unconfirmed leads. R01 maps T003/F02, R02 maps T002/F01, R03 maps T005/F04, V298-COMPAT-01 maps T002 compatibility and v2.9.11 DX tracking. The prior ledger remains the authority: preserve exact predecessor bytes, archive identity, charges and lineage, allowing a native reconciled successor only if supported. Forecast outstanding units, cross-unit/final and specialist obligations before charging; use native adaptive capacity solely when eligible under existing policy. Do not initialize another ledger or reuse v2.9.7 exception; report actual ineligible deficit or immutable-target reconciliation blocker. Compare existing task fingerprints and prior evidence where available; a syntax-only PLAN_OK is not selective invalidation proof. macOS remains REQUIRED/NOT_VERIFIED, no waiver. No new cumulative PR, Ready, merge, tag, hosted workflow or release.
### Owner-approved R02 final discovery correction (v9)

The independent pre-merge native check confirmed a material composed regression on e6b24bb9de8542980381a64d352545f44a731d8c: in a Git monorepo child, empty validation-only .b3 changes implicit project configuration selection from parent value 7 to personal fallback 3 without warning; explicit parent remains 7, actual child config gives 9. This can be left by the already witnessed conservative R02 handoff. Owner directed fix and release; reopen affected T002/T008/T009 only plus proven dependent checks. A narrow rule for implicit discovery must distinguish actual local configuration intent from an empty validation-only marker while preserving legitimate local configuration, standalone/non-Git roots, explicit root, verified Git/implicit run-context, fail-closed unsafe/malformed/tracked inputs and lock ownership. Never delete unowned directories. Exact previous full suites and receipts remain historical; no stale PASS or arbitrary ledger retarget. On the new candidate run discriminating native RED/GREEN and complete affected scoped Windows/Linux controls, independent review, exact native static/context/metadata and fresh candidate identity; determine applicable full verification for the new source through the existing contract and explicit owner release decisions. Do not repeat already completed historical matrices solely for unchanged unrelated inputs. Post-merge one SHA-bound Windows release-proof full execution and applicable one Linux full release verification, no duplicate separate full commands, required actual proof and package checks. The prior owner's three exact-e6b24bb exceptions cannot silently transfer to a new candidate. No branch protection bypass, release conditional on actual verification and new applicable authorization.
## Requirements
- REQ1: Reconcile historical Linux discrepancies by case and environment, with preserved raw RED/GREEN evidence and explicit unknowns.
- REQ2: F01 configuration mutation correctness under concurrency; serialize or reject conflicting complete transactions without lost successful changes.
- REQ3: F02 correct verified bare repository root and state identity, preserve invalid topology rejection and zero-Git paths.
- REQ4: F03 both JSON parsers implement RFC 8259 boundary whitespace, preserve string Unicode, BOM and duplicate semantics.
- REQ5: F04 verified GitHub commit pagination with supported explicit size and bounded, fail-closed accumulated evidence.
- REQ6: Isolate test fixtures from accidental ancestors and retain intentional adverse topology controls.
- REQ7: Consistent version/installation/release preparation, checksums, installation, upgrade and rollback.
- REQ8: Independent cross-review, root/sibling remediation, current verification and genuine native accounting.
- REQ9: Freeze final exact candidate, full applicable Windows/Linux/MSRV/Node/packaging and platform policy, one Draft PR with honest readiness.

## Invariants
- INV1: Preserve authority, real independent review, ownership, native gate/receipt freshness, worktree isolation, existing pass-log accounting and failure semantics.
- INV2: Preserve historical artifacts and negative controls; no manufactured PASS, silent skips, retrospective charges, or undocumented environment corrections.
- INV3: Smallest evidence-backed change; zero new dependencies, existing 14 commands/6 roles, host-neutral, Rust 1.75 MSRV and static always-on <=13,567 B with zero warnings. No unrelated formatting.
- INV4: Keep personal/project config policy boundary, safe filesystem topology and paths, legitimate error/compatibility behavior; do not lower validation for a fixture.
- INV5: v2.9.7 owner exceptions expired. Current platform policy applies; Windows/Linux mandatory, macOS required when triggered or stronger contract applies, uncertainty blocks, no Mac PASS by inference, live IDE optional, Actions DEFERRED_BY_OWNER.

## Exclusions

F05–F10, v2.9.9 efficiency/token optimization (including separate base advancement and Bugbot accounting studies), v2.9.10 self-evaluation/OBS-01/02, v2.9.11 DX/integration and v3.0 stabilization. No caching redesign, broad file splits, new features/roles/commands, installer architecture, ledger migration/reset/cap policy, host CLI, or unrelated context growth. [Decisions 027](../decisions/decision-027-core-maintainability-structural-simplification.md) and [028](../decisions/decision-028-v2-9-5-research-closure-and-deferred-optimizations.md) remain historical, not mandates.

## Technical context
- canonical_checks: b3 context measure --strict

Native `b3 guard plan-check --plan-path research/validation/v2-9-8-master-plan.md`; run before implementation and each scoped plan revision. Parent validates actual integrated eligible task outputs and plan fingerprints, not hypothetical future completions. Use released exact B3 v2.9.7 executable while runtime unchanged; candidate-built native thereafter. Pin Rust 1.100.0 with locked/offline commands, actual MSRV 1.75.0 and actual Node 22/24. Relevant exact selectors must execute nonzero selected intended cases. For all claims preserve command, cwd class, revision/tree, env/toolchain/thread/root identities, stdout/stderr, duration, exit and test-name counts, evidence SHA-256; raw logs outside production tree and durable evidence archive. Keep old failed attempts separate from current evidence.

## Size and split check
- estimate: XL
- risk: HIGH
- warning: split

## Dependency and execution waves

T001 historical matrix uses exact separately isolated release checkout; T002–T005 independent characterization can run while it executes. After PLAN_OK and own reproducible contract witness, the four workers implement in their disjoint worktrees; T001 cannot be contaminated by candidate implementation. T006 follows integration of T001–T005, writing only confirmed fixture paths. T007 follows functional integration. T008 cross-review and remediation precede T009 exact-candidate verification.

```mermaid
flowchart TD
  A[T001 historical matrix] --> F[T006 fixture isolation]
  B[T002 config] --> F
  C[T003 bare root] --> F
  D[T004 JSON] --> F
  E[T005 pagination] --> F
  F --> G[T007 release preparation]
  G --> H[T008 independent review]
  H --> I[T009 exact final verification]
```

One writer per shared file. F01 owns config/fs/adapter-init and associated configuration tests, F02 owns git root selection and state topology tests, F03 owns JSON parser and inline tests, F04 owns PR pagination and mock lifecycle tests. T006 serializes any shared fixture edits after those tasks; if a proved fixture sits outside listed scope, amend plan narrowly before editing, preserve valid fingerprints. Parent owns this plan, index, integration, report identities and existing v2.9.8 formal campaign ledger. Worker authors never self-approve. Each increment: characterize, RED, smallest fix, GREEN and unaffected/negative control, independent frozen read-only coworker inspection; integrate only verified changes. Cross-review cohorts freeze exact candidate before fixes, root-dedupe findings, dependency-order remediation, rerun affected checks and fresh independent review. Scoped revert only; never reset user work/ledgers, force push, remove meaningful assertions or modify permissions.

Review capacity forecast: before formal review, freeze actual comparable base and cumulative scope; run native `diff-scope` and `review-inventory`. Unit count/size/risk unknown until measured, forecast mandatory unit + cross-unit + final + triggered specialist/behavioral obligations and reasonable remediation headroom; calculate native standard default using actual units (XS/S/M resolved preference, L/XL 12, XXL max(24, ceil(2.5×units)+2)), no hardcoded cap, no inherited v2.9.7 ledger. T008 forecasts capacity and performs static independent review. The original v2.9.8 run/ledger was initialized once at the v7 candidate. For v8, once all T009 tracked readiness/prevalidation docs and other changes are integrated and the new final candidate is frozen, reconcile that existing ledger using supported native primitives before formal charge recording; keep actual consumed charges, unit/cross/final/receipt bindings; do not claim gate PASS on an independent review transcript alone. If scope changes use supported reconciliation and only eligible deterministic adaptation; same-base identity, no migration or old exception. Ineligible deficits are blockers; complete other work honestly.

Platform applicability: F01 persistence/locking and F02 filesystem topology may have material macOS applicability; assess exact implementations with source-backed rationale, stronger contracts and distribution; prior local waiver expired. Missing required/uncertain Mac native execution blocks readiness, never fake PASS. Windows/Linux required, Actions disabled/deferred, optional live IDE not verified. Release version remains 2.9.7 until T007; Unreleased afterward, no published-asset claims before release.

## Tasks

### T001
- depends_on: []
- scope: research/validation/v2-9-8-t001-linux-discrepancy.md
- read_only_deps: docs/roadmap.md, research/decisions/decision-030-post-v2-9-7-roadmap.md, research/validation/v2-9-7-release-readiness.md
Historical src/git.rs, src/config.rs, src/guard/paths.rs, src/context.rs, Cargo manifests and tests are read-only at the pinned v2.9.7 release SHA, not mutable campaign inputs. Their current-branch evolution must not invalidate the historical fixed-revision observations.
- reqs: REQ1, INV1, INV2, INV3, INV4
- acceptance_criteria:
  - AC1: Freeze clean historical tag/tree, Linux distro/Git/Rust/Node/fixture runner environment. Audit reported 846P/15F of 861 (12 topology incl bare, three config); prior independent 861/861. Original names/logs unavailable unless found; neither claim all 15 product defects nor dismiss. Capture exact full discovered and actual names, terminal diagnostics and per-suite totals for each neutral/valid enclosing Git/placeholder .git root × 2/4 test threads.
  - AC2: Isolate matched path lengths and per-row HOME/USERPROFILE/TEMP/TMPDIR/state, pinned executable, no remote thread mutation, no test exclusions. Identify repeated case-level causes/frequencies, compare Git behavior; each observed failure classified PRODUCT_DEFECT/TEST_FIXTURE_DEFECT/ENVIRONMENT_DEPENDENT/NOT_REPRODUCED/UNRESOLVED with evidence and retain all RED. Confirm ordinary neutral positives and intentional invalid-topology negatives.
  - AC3: Record original audit limitation (names/logs not supplied), distinguish reconstructed equivalent from true original case, report any unmatched failure counts and residual uncertainty. Provide exact affected fixture selectors for T006, preserve raw durable logs and hashes.
- verification: cargo test --locked --offline --no-fail-fast -- --test-threads=2

Objective/source: reproduce the external audit at the historical release, not new source. Current likely accidental ancestor scoping plus real F02; test hypothesis via 6 complete matched executions, no invented attribution. Additional commands each topology `--test-threads=4`, inventory list, Git root/placeholder checks. Independent Linux worker owns evidence; Parent/independent reviewer compare counts and controls. Rollback none (read-only candidate); disposable fixtures kept or archived. Completion report separate historical and integrated results; no production change, no masking topology hazards.

### T002
- depends_on: []
- scope: src/config.rs, src/fs.rs, src/adapters/common.rs, tests/config_and_routing.rs, tests/adapters_and_hosts.rs, docs/configuration.md, research/validation/v2-9-8-t002-config-concurrency.md
- read_only_deps: src/adapters/product.rs, src/adapters/global.rs, src/adapters/sync.rs, src/guard/paths.rs
- watched_paths: Cargo.toml, src/config.rs, src/fs.rs, src/adapters/common.rs
- reqs: REQ2, REQ3, INV1, INV2, INV3, INV4
- acceptance_criteria:
  - AC1: Reproduce lost successful distinct-key updates under synchronized independent CLI writers on disposable personal/project config; audit reported 5/20 pairs all 40 exits successful, not a fixed rate. Source set reads/edits/validates then atomically replaces without serializing entire transaction. Inspect explicit init/force and adapter optional init create/write callers, read dependencies, and same/cross-layer validation. Demonstrate deterministic ordering or explicit conflict.
  - AC2: Smallest reusable existing lock or bounded path-specific transaction guard protects first read/existence check through parsing, comment-preserving edit, semantic validation and persistence. Same-target successful independent updates survive, conflicting same-key operations serialize or explicitly reject; invalid input/rejected operation preserves previous valid bytes. Preserve project-tracked/reparse refusal, personal/project precedence, dry-run read-only, atomic replace and safe init. Handle interrupted writer/lock and cleanup fail closed; do not unlink another owner's lock; analyze cross-layer lock order and validation, no deadlock or silently weakened invariant.
  - AC3: Deterministic barrier-based RED witness on old transaction and GREEN controls, actual independent process, same/different key and target, init/set ordering, rejected malformed/tracked/unsafe paths, comments/LF/CRLF and recovery. Verify preservation and relevant adapter caller behavior; selected exact native cases and full config suite, no timing-only correctness argument.
  - AC4 (confirmed T003 consumer sibling, plan v2): On implicit --run-id/--namespace route require actual verified Git root; historical exact CLI succeeds on malformed empty .git ancestor although Git rejects it, whereas true outside repo fails and valid parent succeeds. Preserve the explicit --repo-root contract, ordinary non-run/global config routes, explicit --inherit semantics, no Git subprocess and valid bare/linked topology; test neutral/valid/placeholder and explicit-root controls. This correction remains in config writer T002 to avoid overlapping F02 writes. Record separate cause/evidence and revalidate after shared root fix integration.
  - AC5 (confirmed T002 compatibility correction, plan v6): Preserve independent personal/project writes when an optional opposite-layer dependency is positively obstructed by a plain regular-file ancestor. Published v2.9.7 permits the writable target; integrated T002 newly rejects it while creating the impossible dependency lock. Skip only that dependency lock when no cooperating B3 writer can create the path; keep actual target lock, normal validation, missing eligible dependencies, tracked/reparse refusal, held locks and ambiguous permission/stat cases fail-closed. Reproduce predecessor RED and corrected GREEN in both directions where supported, preserve obstruction bytes, direct target refusal and valid contention controls. No permission changes or runtime redesign.
  - AC6 (R02): Independently characterize temporary dependency directory disappearance between preparation, waiting and acquisition. Cover missing personal/project layers, nested components, same/mixed writers and init/set, success/rejection, contention, permissions and foreign content. Confirm spurious failure versus lost successful update; add controlled deterministic witness and actual native CLI controls. If confirmed, narrowly retry transient disappearance by rebuilding and reacquiring the complete ordered lock set; bound retries, preserve ownership, path checks, cross-layer validation, atomicity, clean owned validation-only dirs when safe (document the already witnessed conservative empty-directory handoff; AC8 makes retained empty marker harmless), no stale-lock removal. Preserve AC1-AC5, existing negative controls, exact RED/GREEN and independent review.
  - AC7 (V298-COMPAT-01): Verify current read-only missing dependency behavior vs published v2.9.7, preserve fail-closed semantics unless narrowly proven safe; document blocked layer, tested recovery, explicit abandoned-lock ownership guidance and v2.9.11 DX follow-up, not historical OBS-01/02.
  - AC8 (R02 final discovery): Reproduce exact four-case monorepo native witness from e6b24bb using disposable parent/child and personal configuration. Only a positively verified plain empty validation-only child .b3 must not shadow a distinct enclosing verified Git project; lock-only/nonempty, unreadable, uncertain or unsafe shapes retain prior local/fail-closed behavior; actual local config override, explicit root, non-Git standalone markers and all implicit run-context, unsafe/malformed/tracked config and no-write controls retained. Test actual native before/after with exact observed values and paths, include meaningful sibling cases; preserve the bounded lock retry and conservative ownership cleanup. Scope src/config.rs, tests/config_and_routing.rs, applicable configuration guidance and T002 evidence only.
- verification: cargo test --locked --offline --test config_and_routing

Owner F01 implements after own RED; source candidate shared file writes only if necessary. Independent reviewer from non-author cohort inspect transaction ownership, path identity aliases, interrupted/rejected and same/cross-layer behavior; run `cargo test --locked --offline --lib config::`, applicable `--test adapters_and_hosts` selectors. Reuse existing primitives where justified, no generic new locking framework. Rollback scoped commit if invariant fails; preserve fixtures/logs, never undo user config. Completion exact RED/GREEN, legitimate alternate, caller review; record explicit limitation if waiting/recovery is bounded.

### T003
- depends_on: []
- scope: src/git.rs, src/guard/paths.rs, tests/state_home_worktrees.rs, research/validation/v2-9-8-t003-git-topology.md
- read_only_deps: src/config.rs, src/context.rs, src/guard/verify.rs, src/guard/packets.rs, src/hook/install.rs
- watched_paths: src/git.rs, src/guard/paths.rs, tests/state_home_worktrees.rs
- reqs: REQ3, REQ8, INV1, INV2, INV3, INV4
- acceptance_criteria:
  - AC1: Reproduce verified bare at requested root nested within real Git checkout/placeholder .git vs standalone. Current nearest .git walk in find_git_top_level_pure_fs precedes validated bare layout; canonical_repo_root then computes common identity for wrong ancestor. Compare actual Git root/common-dir and native state key; distinguish malformed fixtures from product defect.
  - AC2: Give precedence to verified bare root at allowed candidate path using existing pure-FS verification (regular HEAD, objects/refs or supported layouts, no unsafe core.worktree/reparse), retain fail-closed invalid/malformed markers and normalized path boundaries. Do not make ordinary zero-Git callers spawn Git; assert no state written to enclosing repositories. Review config discovery, context resolver/spool and state/verify consumers; narrow src/guard/paths.rs only if required.
  - AC3: Actual native tests for standalone/nested valid bare beneath valid/placeholder parent, ordinary/nested normal, linked worktree, supported Git dir layouts, invalid malformed or unsafe topology, no unintended state writes; compare expected with Git itself, verify current negative controls. RED on bare predecessor, GREEN exact native identity and unchanged controls.
  - AC4 (independently reproduced F13 related snapshot correctness defect, plan v5): Historical exact native F13 delta sometimes omits a real edited docs path; an 80-run local CLI characterizations witnessed one wrong snapshot blob despite ordinary Git seeing the edit. A same-byte fresh index copy changes its mtime and defeats Git racy-clean recheck; a copy preserving source index mtime restores ordinary diff/add and correct blob. Correct only temporary-index copy semantics in src/git.rs, not performance/cache redesign. Preserve source-handle index mtime or equivalent demonstrated Git correctness, fail closed on copy/metadata errors, no real index/worktree changes, secret exclusion and unborn/staged/untracked/deletion behavior intact. Add discriminating deterministic regression (ordinary Git sees edit, same-second dirty data, prior native wrong snapshot/delta, corrected exact path/blob, source index/other valid controls unchanged), verify actual MSRV1.75 and Windows/Linux behavior. Preserve F13 original assertion, no fixture workaround or stale proof.
  - AC5 (R01): Independently compare Git and actual B3 CLI for standard/detached and nested bare, non-UTF-8 and unsupported representations, symlink/reparse, missing/invalid configuration, incomplete shapes, ordinary and linked worktrees. Distinguish structural administrative boundary from supported verification; confirmed inner boundary must never redirect state to unrelated parent, unsupported layouts fail closed, legitimate incomplete shapes retain fallback. No weakening of existing verification and zero-Git paths. Record root/common identity, state directories, parent preservation, context/config/verification consumers and native RED/GREEN controls. Preserve AC4 F13 snapshot correctness.
- verification: cargo test --locked --offline --test state_home_worktrees

F02 owner, independently reviewed by non-author filesystem/security reviewer. Additional targeted `cargo test --locked --offline --lib git::`, relevant path/config/context tests, platform path controls. No refactor or generic topology scanner. Rollback only scoped commit, no user state edits; preserve previous failure diagnostics.

### T004
- depends_on: []
- scope: src/json.rs, research/validation/v2-9-8-t004-json-grammar.md
- read_only_deps: src/guard/test_proof.rs, src/pr/github.rs, src/pr/gh_exec.rs, src/adapters/common.rs, src/hook/dispatch.rs
- watched_paths: src/json.rs, Cargo.toml
- reqs: REQ4, INV1, INV2, INV3, INV4
- acceptance_criteria:
  - AC1: Verify shared parse_json_inner for strict and non-strict. Current Unicode trim accepts non-grammar boundary whitespace though skip_ws is SP/TAB/CR/LF. Reproduce both APIs vs [RFC 8259 section 2](https://www.rfc-editor.org/rfc/rfc8259#section-2); minimal grammar-specific trim or equivalent, preserve existing contiguous leading BOM and empty/duplicate policies.
  - AC2: Cover valid whitespace before/after, NBSP/VT/FF/other Unicode at both boundaries and mixed/interior, valid nested Unicode strings/escapes, empty/malformed/BOM ordering, strict duplicate rejection/non-strict last wins. Confirm unrelated tokenization/depth behavior and actual parser->caller error parity in affected tests. Distinguish callers' intentional envelope normalization from boundary grammar; no speculative envelope policy change.
  - AC3: Exact paired RED/GREEN on predecessor vs candidate both public APIs including correct alternate positive controls and existing JSON tests. No parser redesign/dependency.
- verification: cargo test --locked --offline --lib json::tests

F03 writer and independent non-author reviewer; read caller contract and relevant native PR/test-proof/hook controls integrated. If actual separate caller contract defect proves necessary, plan narrowly before change. Rollback scoped commit only.

### T005
- depends_on: []
- scope: src/pr/github.rs, tests/pr_feedback_lifecycle.rs, research/validation/v2-9-8-t005-pagination.md
- read_only_deps: src/pr/gh_exec.rs, src/pr/verify.rs, src/json.rs, skills/engineering/pr-feedback/references/github-adapter.md
- watched_paths: src/pr/github.rs, tests/pr_feedback_lifecycle.rs, src/json.rs
- reqs: REQ5, INV1, INV2, INV3, INV4
- acceptance_criteria:
  - AC1: Confirm [official GitHub Get a commit endpoint](https://docs.github.com/en/rest/commits/commits#get-a-commit): default representation files threshold 300 distinct from explicit per_page max100, total API bounded. Current first request no page size, later per_page=300, early stop short <300. Reproduce with disposable mock, no real thread mutation.
  - AC2: Consistent supported explicit page size <=100 from first request through bounded pages; verify positive required paths and renamed previous paths only from valid response for intended commit; malformed/missing/inconsistent/oversized/repeated pages/identity or missing files fail closed, preserve API error classification. Short/empty/limit with missing path cannot resolve; stop early only if all required path evidence already verified; previous reachability/receipt/thread/authorization gates intact. Do not require unnecessary total enumeration where positive evidence is complete.
  - AC3: Deterministic single/multiple/exact boundary, later files and renames, missing/empty/early termination/page limits/repeated pages/API errors/inconsistent partial/wrong sha controls. Actual resolve mock witness must observe zero mutation for negative/incomplete cases, permitted actual mock positive, preserve previous lifecycle controls. RED original wrong params, GREEN same mock correct params.
  - AC4 (R03): Verify official Get a commit response contract and actual mock resolution behavior before editing. Validate sufficient consistent change evidence, explicit unchanged/unknown/missing or malformed status according to provider contract, valid rename/previous identity and contradictions. All observed invalid evidence on a page fails closed; valid provider alternatives and early positive completion preserved. Negative local mock cases prove zero mutations and preserve receipt, ancestry, authorization, pagination, SHA and partial/duplicate page controls; never mutate real review threads. Record RED/GREEN and independent review.
- verification: cargo test --locked --offline --test pr_feedback_lifecycle

F04 writer with independent PR/security review, inspect receipt scope, path normalization and unchanged consumers before integration. No live destructive test, new API/role/budget or broad provider abstraction. Rollback scoped commit; record official source date and verified mock requests.

### T006
- depends_on: [T001@integrated, T002@integrated, T003@integrated, T004@integrated, T005@integrated]
- scope: src/config.rs, src/context.rs, src/guard/mod.rs, src/guard/paths.rs, src/guard/verify.rs, src/hook/dispatch.rs, tests/common/mod.rs, tests/config_and_routing.rs, tests/guard_security_and_behavior.rs, tests/native_core_behaviors.rs, tests/pr_feedback_lifecycle.rs, tests/run_intelligence.rs, tests/state_home_worktrees.rs, research/validation/v2-9-8-t006-fixture-isolation.md
- read_only_deps: src/git.rs, src/fs.rs, src/json.rs, src/pr/github.rs, research/validation/v2-9-8-t001-linux-discrepancy.md
- watched_paths: src, tests, Cargo.toml, Cargo.lock
- reqs: REQ1, REQ6, INV1, INV2, INV3, INV4
- acceptance_criteria:
  - AC1: Use actual T001 case names/diagnostics and integrated F01–F04 results. Only confirmed fixture isolation edits within test bodies/helpers (including cfg(test) source); no production relaxation or broad unrelated fixture refactor. Normal fixture must be independent of accidental enclosing Git/placeholder, intentional adverse topology tests remain and assert same runtime failure. For another proved sibling file, narrowly revise plan before writer.
  - AC2: Compare candidate exact same root/thread matrix, all selected/discovered counts and negative topology controls. Test neutral, valid and malformed parent ancestors including genuine nested bare; preserve meaningful assertions. If unresolved failures or environmental condition, document case/causal evidence without reclassification by convenience.
  - AC3: Pair each confirmed fixture root's baseline RED/candidate GREEN and valid alternative, independently check no runtime bypass or removal, rerun actual six full candidate matrix rows or preserve explicit externally blocked row. Record raw hashes, frequency, old and new totals.
  - AC4 (confirmed fixture root map, plan v3): Add opt-in test-only neutral fixture allocation in existing support modules (src/guard/mod.rs and tests/common/mod.rs), not a blanket TMPDIR/environment change or new runtime helper. Verify configured neutral base selected unchanged, valid and placeholder Git ancestors rejected with safe bounded neutral fallback, symlink/unknown ancestry rejected, no valid fallback explicit failure. Keep intentional actual Git and invalid-topology fixtures on original process temp roots and preserve all selectors. Prune fixture must validate RC0/exact run identity and absolute canonical path containment within known state root before consuming output or filesystem writes/deletion; error text and outside-root/symlink controls reject without side effects.
  - AC5 (confirmed valid-ancestor-only fixture cases): Actual historical full valid-parent row and 2/2 exact selectors reproduce pr_state_safety_locks_worktrees_and_verify true-non-Git fixture and verify_run_pre_exec_invalidation_without_post_exec_unchecked_delete under valid Git ancestor; neutral and placeholder 2/2 each PASS. Isolate only the intended non-Git PR fixture and the deliberate inner HEAD corruption receipt fixture from ambient valid Git. Preserve original post-exec Git failure/receipt invalidation assertion; independent valid-parent witness shows INPUT_MUTATED failure receipt and VERIFY_FAILED_RECEIPT (no stale PASS), not runtime relaxation. Keep all other mock PR and receipt checks in original scope.
  - AC6 (scope-preserving staged freshness clarification, plan v7): Complete the six already-started exact fixture-candidate rows at 79e58c2f2f5fadf6c4650366a1293f65bca5efb7 without interruption; retain their original revision and full counts. T002 AC5 was independently confirmed after this candidate was frozen. To reaccept T006 after that narrow correction, verify unchanged fixture source identities except the separately reviewed additive config test, and rerun the full affected config suite, applicable config library/adapter and matched fixture controls on exact 428ce3f530df11df3e8ff5e7128a6a5a927b0a89 in neutral/valid/placeholder roots at 2 and 4 test threads. No stale results labeled current. This staged combination permits T007 only after all actual rows/affected controls pass; T009 still requires all six full rows, full Windows/Linux and every applicable gate on the immutable final SHA/tree, with no reuse of stage rows as final verification.
- verification: cargo test --locked --offline --no-fail-fast -- --test-threads=4

T006 owner assigned after F01–F04 merge; full matrix T009 may use exact immutable T006/T009 overlap only when revision-bound contract permits, otherwise rerun final. No alters to tests merely for passing, no skipped/ignored, no ambient .git deletion outside isolated fixture. Rollback scoped fixtures only, preserve repro logs and old failures.

### T007
- depends_on: [T006@integrated]
- scope: Cargo.toml, Cargo.lock, CHANGELOG.md, README.md, adapters/README.md, adapters/codex/README.md, adapters/antigravity/README.md, scripts/README.md, docs/ci-architecture.md, research/validation/v2-9-8-t007-release-preparation.md
- read_only_deps: scripts/bootstrap-b3.ps1, scripts/bootstrap-b3.sh, scripts/ci-preflight.ps1, scripts/ci-preflight.sh, .github/workflows/release.yml, .github/workflows/ci.yml, tests/bootstrap_lifecycle.rs
- watched_paths: Cargo.toml, Cargo.lock, scripts, adapters
- reqs: REQ7, INV1, INV2, INV3, INV5
- acceptance_criteria:
  - AC1: After functional integration bump package/lock to 2.9.8, Unreleased changelog scope only, actual CLI version locked build, zero deps/MSRV1.75 preserved. Compare PR #180 current release docs, keep actual published tag and asset names v2.9.7 until owner publication; no invented v2.9.8 checksums/date/assets.
  - AC2: Isolated pinned locked binary build and local checksummed candidate bundle; verify expected platform/version (Windows x64 prebuilt existing distribution, Linux native source; Mac conditional), actual previous v2.9.7 binary checksum, clean install, upgrade, rollback, re-upgrade, bad hash/incorrect version/missing assets reject preserving active/backup. No owner global installation, no tag or publish.
  - AC3: Review README, host docs, bootstrap references and release instructions for truthful version pin, exact linkage and support; preserve historical links/changelog and existing CI contract. Candidate build artifact never represented as published.
- verification: cargo metadata --locked --offline --no-deps

Parent or release-prep worker after integration, independent reviewer verifies package/version/assets and supported bootstrap flags. Additional actual release build, `cargo test --locked --offline --test bootstrap_lifecycle`, scoped docs links. Rollback version/metadata scoped commit only, preserve existing global and published state. Do not redesign installer or site; deployment follow-up later.

### T008
- depends_on: [T007@integrated]
- scope: research/validation/v2-9-8-t008-cross-review.md
- read_only_deps: research/validation/v2-9-8-t002-config-concurrency.md, research/validation/v2-9-8-t003-git-topology.md, research/validation/v2-9-8-t004-json-grammar.md, research/validation/v2-9-8-t005-pagination.md, research/validation/v2-9-8-t006-fixture-isolation.md, review-loop/spec.md, review-loop/convergence.md
- watched_paths: src, tests, docs, Cargo.toml, Cargo.lock
- reqs: REQ8, INV1, INV2, INV3, INV4, INV5
- acceptance_criteria:
  - AC1: Independent frozen review cohort on integrated candidate, actual source and unchanged consumers; assess transaction concurrency/ownership/recovery, topology/state identity, parsers/compatibility, pagination evidence and no mutation, portable fixture negatives, version/docs, architecture/security/behavioral obligations from native inventory. No self-approval. For each finding root cause witness, original RED, candidate GREEN, unaffected and related sibling control; count unique confirmed, introduced, recurring, corrective rounds vs review-only refreshes.
  - AC2: Parent consolidate and resolve confirmed material findings on original task authorized paths, reopen/amend only affected task/evidence if needed; preserve history and native selectively invalidate. No artificial resets, no arbitrary cap, no unrelated feature. Independently rereview corrected revision and rerun affected tests until no actionable blockers or genuine limits.
  - AC3: Freeze actual cumulative inventory and budget forecast; existing v2.9.8 native ledger (no new/reset ledger, no v2.9.7 reuse or exception), current default provenance, native supported reconciliation and independent review evidence/charges. Formal reviews on immutable final scope with current full receipt are T009 prerequisites, not marked complete here without native gate evidence.
- verification: b3 guard review-inventory --base-sha ae6927fe74deffe57dc6d99993fcf8aa9caa243c

Parent owns integration/ledger; fresh independent reviewer who did not implement any fixes, specialists as triggered; record remaining uncertainty and actual cap/deficit. Remediation within prior scope only with plan-governed re-opening. Rollback scoped commits, never ledger/evidence deletion or lowering gates. No quantitative quality improvement from this campaign alone.

### T009
- depends_on: [T008@integrated]
- scope: research/validation/v2-9-8-release-readiness.md
- read_only_deps: docs/roadmap.md, docs/ci-architecture.md, review-loop/spec.md, workflows/references/research-ship-gates.md, scripts/README.md, research/validation/v2-9-8-master-plan.md
- watched_paths: src, tests, scripts, docs, adapters, Cargo.toml, Cargo.lock, CHANGELOG.md, README.md, .github/workflows
- reqs: REQ9, REQ1, REQ7, REQ8, INV1, INV2, INV3, INV4, INV5
- acceptance_criteria:
  - AC1: Freeze exact final HEAD/tree and current origin/main/merge base/clean preview, verify no unexpected diff or dirty state. Native plan-check, scope/inventory/allowed mechanical/symbol, strict context 13,567 B/0,14 commands/6 roles/0 deps, package version locked. On exact candidate actual Windows and Linux full native suites with discovered-vs-executed name parity, F01–F04 selected controls, T001/T006 candidate matrix, fmt, Clippy warnings denied, pinned debug/release locked build, actual Rust1.75 all-target + lib, Node22 and24 grader and applicable extension/replay, docs paths/anchors and syntax, packaging/installation/checksum upgrade/rollback. Record failures and corrected reruns, no silent exclusions. Reassess macOS material applicability and stronger contracts; NOT_VERIFIED and blocker if required but unavailable. Actions DEFERRED_BY_OWNER, live IDE optional/NOT_VERIFIED.
  - AC2: Actual exact native verification receipt(s) and SHA-bound preflight proof where applicable, independent current scope/unit/specialist/cross/final review and behavioral obligations; run native ledger gate and read-only merge-policy. No stale/fabricated PASS or previous owner exception; if governance or platform blocker, preserve as explicit No-Go and complete independent authorized checks. Revalidate affected evidence if candidate/base changes; no source commit after proof without required rerun.
  - AC3: Exactly one cumulative existing/new Draft PR release/v2.9.8→main including exact HEAD/base/preview, T001–T009 matrix, F01–F04 root and RED/GREEN, per-case Linux discrepancy, review and real ledger accounting, Windows/Linux/MSRV/Node and package, actual remaining blockers, macOS disposition and future exclusions. Do not Ready/merge/tag/publish. Keep raw logs outside tree; use PR for final immutable verification, only historical/prevalidation notes in tracked readiness report before freeze.
- verification: cargo test --locked --offline --no-fail-fast

Parent and independent final reviewer, Windows/Linux validation workers where safe. Final task only accepted with actual current evidence; if not achievable, exact partial disposition and recommendation. No adjustment to policy to manufacture acceptance. After freeze, record execution outcomes in immutable external evidence and PR, not a retrospective source PASS that changes tested identity.
