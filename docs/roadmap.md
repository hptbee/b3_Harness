# B3 Harness roadmap

**Current baseline (2027-01-02).** [v2.9.10 - Harness Self-Evaluation & Workflow Quality](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.10) is the stable released baseline, at `3b849e6f8e3dc87bd6a5c7330284b3f689573b74` ([#192](https://github.com/hptbee/b3_Harness/pull/192)); Windows x64, Linux x64, and macOS arm64/x64 binaries and `SHA256SUMS.txt` are published. See the [changelog](../CHANGELOG.md) for release history and [system lifecycle](system-lifecycle.md) for component maturity.

## North star

Deliver more changes that pass independent checks on the first attempt while reducing **total cost per verified result** (implementation, review, fixes, re-verification, integration, and human intervention).

Keep the [architecture](architecture.md) host-neutral: the host runs the model and tools; Rust `b3` enforces deterministic contracts, permissions, and evidence. Preserve zero-Git paths, the dependency-free runtime, and thin adapters. Reuse existing commands, roles, and on-demand guidance before expanding the catalog.

## Path to v3.0 Stable

v2.9.8 isolated correctness fixes so that later comparisons start from a reliable baseline. Next, measure repeated work, evaluate review quality and test the developer experience across installations. [Decision 030](../research/decisions/decision-030-post-v2-9-7-roadmap.md) records how the product audit changed the sequence. The v2.9.8, v2.9.9 and v2.9.10 milestones below are historical; v2.9.10 was merged in [PR #192](https://github.com/hptbee/b3_Harness/pull/192), tagged at `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, and published by the canonical release workflow. v2.9.11 was expanded by owner authorization on 2027-01-02 to **13 Waves / 48 tasks** ([Master Plan v3](../research/validation/v2-9-11-master-plan.md)) in cumulative Draft [PR #193](https://github.com/hptbee/b3_Harness/pull/193); merge, tag and release remain pending owner authorization. Later milestones (`v2.9.12`, `v2.9.13`, `v3.0 RC`, `v3.0 Stable`) describe proposed work. The [release history](../CHANGELOG.md) records what shipped.

[v2.9.8 hotfix](#v298--reliability--correctness-hotfix) · [v2.9.9 efficiency](#v299--execution-efficiency--token-optimization) · [v2.9.10 evaluation](#v2910--harness-self-evaluation--workflow-quality) · [v2.9.11 developer experience](#v2911--developer-experience--product-integration) · [v2.9.12 agent autonomy](#v2912--advanced-agent-autonomy--multi-agent-coordination) · [v2.9.13 B3 Lite](#v2913--b3-lite--distribution-profiles) · [v3.0 release criteria](#v30-release-candidate--v30-stable)

```mermaid
flowchart TD
    Done["v2.9.4 released: core reliability + integration hardening"] --> Field["Field validation on frozen baseline"]
    Field --> Tune["v2.9.5 released: Adaptive Execution & Context Efficiency"]
    Tune --> Hosts["v2.9.6 released: Quality, Review Effectiveness & Host Integration"]
    Hosts --> Audit["v2.9.7 released: Root Cause & Recurrence Prevention"]
    Audit --> Patch["v2.9.8 released: Reliability and correctness hotfix"]
    Patch --> Cost["v2.9.9 · Execution efficiency and token optimization"]
    Cost --> Evaluate["v2.9.10 · Harness self-evaluation and workflow quality"]
    Evaluate --> DX["v2.9.11 · Adaptive Governance, Execution Efficiency & DX (13 Waves)"]
    DX --> Autonomy["v2.9.12 · Advanced Agent Autonomy & Multi-Agent Coordination"]
    Autonomy --> Lite["v2.9.13 · B3 Lite & Distribution Profiles"]
    Lite --> RC["v3.0 Release Candidate"]
    RC --> Q{"Release evidence complete?"}
    Q -->|Yes| S["v3.0 Stable"]
    Q -->|No| Fix["Stay on 2.x and close gaps"]
    Fix --> RC
```

For each version, intermediate PRs target its release branch. One cumulative release PR targets `main`. The owner retains the final merge, tag and publication decisions.

### Completed on `main` (v2.9.1 – v2.9.4)

| Delivered | Scope |
| --- | --- |
| **v2.9.1** (#104, `decision-023`) | Read-only `b3-planner`, deterministic `plan-check` traceability/contract/placeholder validation, `run-check` readiness guards, pre-review implementation convergence |
| **v2.9.2** (#106 `decision-024`, #107 `decision-025`) | Shared `build-method.md`, structured required-case proof (`src/guard/test_proof.rs`), paired pilot fixtures (`tests/fixtures/v292/paired-pilot/`), domain skill effectiveness & activation precision (`-48 B` always-on) |
| **v2.9.3 PRs A–E** (#108–#112, #114) | **PR A** (#108) reliability test foundation (`tests/reliability/`); **PR B** (#109) unified evidence lifecycle & dispatch attempt identity; **PR B.1** (#110) minimal sufficient change guidance; **PR C** (#111) centralized typed lifecycle transitions; **PR D** (#112) unified canonical contracts & serialization; **PR E** (#114) parse-once `PreparedPlanGraph`, `RunVerifyPreload`, and `PlanContractContext` optimizations (broad submodule splits of `runs.rs`/`plan.rs`/`verify.rs` explicitly deferred under `simplest-correct` to avoid unnecessary file churn while preserving the 20-module guard layout) |
| **v2.9.4** (#113, #115 and release follow-up; includes v2.9.3 work above) | Documentation simplification, cross-layer verification and reuse freshness, wave/ledger recovery, workflow and host-adapter parity, hook-install preflight, CI/release hardening. Windows release checks passed; Linux/macOS release binaries and live host runtime checks were not verified by the release. |
| **Initial field evidence** (#116, post-release) | Six Antigravity implementation attempts: Native 2/3 vs B3 3/3 hidden-graded task passes on captured candidates. See the [pilot report](../research/validation/v2-9-4-antigravity-pilot-results.md) for limitations; this is not a completed Ship lifecycle or a controlled efficiency comparison. |

### Quality and field validation through v2.9.7

The v2.9.6 and v2.9.7 campaigns are complete. The owner retains future merge, tag and publication decisions. Use existing capabilities first. Extend them only for demonstrated gaps and defer changes that lack evidence.

#### Field validation — historical v2.9.4 pilot and v2.9.5 comparison baseline

- Keep the released binary and starting repository SHAs fixed for comparisons; use existing small fixtures as smoke checks and representative multi-module product tasks (UI/React/TypeScript, API/data contracts, concurrency and recovery) for field validation.
- The initial Antigravity pilot found a missed cancellation requirement in one Native candidate. B3 stopped before independent review on all three tasks; two Native pre-review snapshots were unavailable. Actual subagent model/effort, runtime tokens, billed cost and comparable end-to-end duration remain `UNKNOWN`. Do not infer speedup or general quality gains from these counts.
- For a targeted comparison, match host/model/effort, prompt intent, starter SHA, budgets and independent hidden acceptance checks; isolate workspaces and state roots, repeat pairs, and capture the [A / B / C observation boundaries](evaluation.md#v291-observation-boundary-quality-protocol-a--b--c) plus finalization. Separate active execution, operator waits and overlap; account for Plan, Build, Review, Fix, Verify, integration and human intervention. Report unavailable fields as `UNKNOWN`, never zero.
- Prioritize two existing [paired-pilot manifest specifications](../tests/fixtures/v292/paired-pilot/README.md): **P07** (serialized API response envelope, wire JSON keys, content type, status/error compatibility and no internal information leaks) and **P12** (actual producer-to-consumer wiring, shared contracts, worker LOCAL receipts vs Parent integrated checks, required-case propagation and ownership/completion of `pending_shared_checks`). Independently passing components are not proof of a passing integration. Both are manifest-only specifications for future live trials; neither is an executable offline replay fixture or a completed live trial. The existing P05/P08 replay controls remain unchanged.
- Use the results to distinguish deterministic CLI overhead, host orchestration overhead, repeated context and review/fix work before selecting optimizations. Live workflow validation was expected under the historical policy; see the [release validation policy](#release-validation-policy) effective v2.9.7. **Benchmarking remains optional**, with no benchmark framework, dashboard or campaign required.

#### v2.9.5 — Adaptive Execution & Context Efficiency

- **[Published on 2026-12-27](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.5), Windows x64 prebuilt only; Linux/macOS build from source:** integrated historical v2.9.5 **T001** ([#123](https://github.com/hptbee/b3_Harness/pull/123) `bf31a9c`, same immutable snapshot ledger hash reuse), **T002** ([#124](https://github.com/hptbee/b3_Harness/pull/124) `6321ddc`, route ownership, adaptive execution, brief reuse/freshness and authorization preservation), and **T014** ([#125](https://github.com/hptbee/b3_Harness/pull/125) `b099771`, review charge accounting, manual capacity advisory and exact-cap/exhaustion guidance).
- **Research closure and deferred optimizations:** see [decision-028](../research/decisions/decision-028-v2-9-5-research-closure-and-deferred-optimizations.md) for canonical Windows synthetic experiment dispositions (historical v2.9.5 task IDs) — **T004** (deferred from production as a conditional v2.9.6+ candidate), **T005** (high-priority conditional v2.9.6 optimization candidate gated on observation/freshness contract clarity), and other deferred and closed research items (`T003`, `T006`–`T012`, and T014 native budget advisory deferred; `T013` closed as intentional compatibility and layered enforcement).
- **Acceptance:** relevant routing, freshness, permission and review regressions pass; no weaker evidence or false `PASS`, no speculative abstraction or default-context growth. Live host efficiency and lifecycle-wide speedups remain `UNKNOWN / NOT_VERIFIED` until substantiated with matched measurements of verified outcomes and total lifecycle cost.

#### v2.9.6 — Quality, Review Effectiveness & Host Integration

- **[Published on 2026-12-27](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.6)** at `ed2bd43cf9afd6362ae8137a12b6cb692a9c6b78`; campaign Master Plan v4 14/14, cumulative #148 and release metadata #154. Windows x64 assets and actual isolated published installation/upgrade/rollback verified; Linux/macOS source-build guidance only. Blind comparison remains BLOCKED/UNKNOWN; no quantitative quality/review-round or efficiency gain claimed.

The [master plan](../research/validation/v2-9-6-master-plan.md) covered evaluation integrity, review guidance, handoffs and release preparation. The [audit](../research/validation/v2-9-6-wave0-audit.md), [metric definitions](../research/validation/v2-9-6-quality-evaluation.md), [host inventory](../research/validation/v2-9-6-maintainability-hosts.md) and [Decision029](../research/decisions/decision-029-v2-9-6-quality-measurement-and-maintainability.md) record the scope and trade-offs.

The [T011 pilot](../research/validation/v2-9-6-pilot-results.md) used v2.9.5 as its comparison baseline. All six public reviewer-only pairs tied on the seeded cases. The blind trial could not start because grader isolation was unverified. GitHub Actions was deferred by the owner. Carry outstanding host, CI and maintenance checks into the integrated audit.

#### v2.9.7 — Root Cause & Recurrence Prevention

- **[Published on 2026-12-29](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.7)** at `6e0523afe25e037a76e74c4488ae7110a3fdc35f`; [PR #178](https://github.com/hptbee/b3_Harness/pull/178) records Master Plan v17, exact release verification and the one-time historical ledger disposition. Windows 846/846 and Linux 861/861 native tests and separate SHA-bound release proofs passed; Windows-only release assets and actual remote installation, upgrade and rollback verified. macOS native is NOT_VERIFIED / DEFERRED_BY_OWNER for v2.9.7 only; live IDE workflows optional/NOT_VERIFIED and hosted Actions deferred. The native historical ledger remained blocked (7/12 unchanged); the scoped [owner exception](https://github.com/hptbee/b3_Harness/pull/178#issuecomment-8172543103) expired with this campaign. No future policy or stronger hosted requirement was waived.
- **Outcome and limitations:** existing navigation, impact closure, review, root/sibling and regression controls strengthened; native reconciliation and Adaptive Review Budget implemented within supported eligibility. Eight nonblind implementation attempts tied (4/4 each); actual first-pass/recurrence/review-round improvement and efficiency remain unproven. The following original v2.9.7 priorities/acceptance criteria are retained as historical scope, not an assertion that every proposed field experiment was performed.

##### Everyday development priorities

Build on the existing 14 slash commands and [native checks](../scripts/README.md). Keep the Rust core dependency-free and the default context budget unchanged. Use optional host and project tools on demand, without adding slash commands, roles or background services.

| Priority and capability | Where it helps | What to demonstrate |
| --- | --- | --- |
| P0 · Code Navigation | `/b3-plan`, `/b3-implement` | Use the host language server to locate definitions, callers, re-exports and tests. Distinguish namesakes across modules. Fall back to text search and mark uncertain matches. |
| P0 · Change Impact & Test Selection | `/b3-implement`, `/b3-refactor`, `/b3-verify` | Use `diff-scope`, `symbol-check` and project test tooling to connect edits to unchanged consumers and shared contracts. Explain test choices. Widen coverage for unresolved dynamic imports and preserve all required checks. |
| P0 · Diff Hygiene | `/b3-review`, precommit | Use Git and `mechanical-check` to flag incidental formatting, line endings, generated files, lockfile drift and public API changes outside scope. Check intentional edits as controls. Never auto-revert user changes. |
| P0 · Delta Review | `/b3-review-loop` | After full initial review, use `diff-scope --prev-sha` and `review-ledger` to show affected callers, unresolved findings and stale reviews. Exercise a base change. Preserve independent, cross-unit and final review requirements. |
| P0 · Verification Diagnostics | `/b3-debug`, `/b3-verify` | Explain why `verify-check` rejected evidence and what must run again. Compare base and candidate under matched conditions. Separate new regressions, existing failures, environment issues and unknown causes. |

**First field check.** Change a shared helper used by two components. Leave one consumer unchanged and give its test a different name. Verify that the selection includes that test, that it catches a fix which breaks the unchanged consumer and that the next review covers both paths. Compare missed consumers, missed defects and unnecessary checks against the current workflow on the same revisions.

**Test evidence.** Evaluate an optional Vitest JSON adapter for the existing [`b3-test-results-v1` format](../src/guard/test_proof.rs). Match file, suite and case against the current run. Distinguish identical names across suites. Ambiguous results, skipped or missing required cases, stale reports and zero selections cannot prove success. Preserve Node test support. Reserve mutation testing for specific gaps in defect detection.

##### P1 · Regression Replay and root-cause analysis

Use `/b3-debug`, `/b3-refactor` and the review loop to reproduce confirmed defects and check related paths. Reuse finding history without introducing a separate tracker.

1. Compare findings across tasks and PRs using the [review convergence criteria](../review-loop/convergence.md). Match the violated invariant, trigger conditions and root cause. Group duplicate reports of one incident. Distinguish an incomplete fix from a regression after a verified fix.
2. Investigate related entry points on the second independent occurrence, or immediately for a severe defect. Fix confirmed defects as they arise. Keep product-specific fixes in the product repository and follow the [lesson review process](system-lifecycle.md) for reusable changes.
3. Prefer one authoritative implementation that rules out the invalid state. Where that is impractical, make the failure observable with a type, lint rule or existing guard. Add regression coverage and reserve written guidance for decisions that still need judgment.
4. Reproduce the original failure, replay the same case after the fix and check a valid alternative. For example, if a review requirement disappears from one entry point, the check should catch that omission while still accepting a genuinely low-risk change.

For each fix, link the failing and passing cases to the revisions tested and identify any untested paths. Report recurrences per comparable opportunity after a verified fix. When the number of opportunities is unknown, give counts only.

##### Full audit and real-world validation

- Reproduce the [`s41` resume-packet fixture failure](https://github.com/hptbee/b3_Harness/pull/148) with short and long Windows temporary paths. Check log trimming under the same budget. Keep the fixture portability issue separate from runtime behavior.
- Before a blind comparison, demonstrate that the worker cannot access the grader or answer key through any available tool. Otherwise record the missing evidence. Keep the evaluation setup outside routine development.

- Audit any completed v2.9.6 maintenance work for behavioral equivalence, cross-module integration, state-transition parity, evidence ownership/freshness, serialization/compatibility, concurrent execution and recovery, authorization/review gates, regression coverage, unnecessary new abstractions and relevant performance regressions. Release readiness depends on correctness and resolved blockers, not arbitrary refactoring targets.
- Re-audit cross-layer identity, paths, evidence ownership/freshness, dispatch, review ledger, merge-policy and failure recovery across the integrated changes since v2.9.1. Rerun full lifecycle regressions on the candidate SHA; remediate confirmed root causes and sibling paths.
- Extend the existing cross-component audit across APIs, FE/BE, services, shared libraries, events and data boundaries. Exercise serialization, nullability, DTO, error/status-code drift, misleading mocks, unchanged consumers, missing wiring, contract changes and rollback, parallel work on incompatible contract revisions, and stale or incomplete integration evidence. Reuse current planning, Build convergence, verification and cross-unit review rather than adding a dedicated Integration Agent or mandatory FE/BE checkpoint.
- Exercise authorization freshness through material replanning/scope expansion, newly destructive actions, wrong operation or revision, changed PR HEAD, interrupted governance changes and revised research/editorial content. Distinguish user authorization, human approval, independent technical review, verification evidence, PR mutation, merge authorization and editorial authority. Stale decisions must not authorize materially different work; unrelated harmless changes should not force reapproval. Validate existing controls before considering a new mechanism.
- When undertaking optional representative product-repo workflows across the supported hosts, distinguish local results, remote CI and live observations. See the [release validation policy](#release-validation-policy). Use targeted paired comparisons where needed to validate an optimization or quantify a claim, not to mandate a benchmark campaign.
- **Evaluation hypotheses (pending live measurement, NOT claimed results):** `>= 85%` first-pass acceptance; relative to baseline, `50%` fewer pre-review defects, `70%` fewer high/critical defects, `70%` fewer missed requirements, `60%` fewer missed edge cases, `40%` fewer review/fix tokens, `30%` fewer total tokens, and `< 5%` extra elapsed time on small low-risk tasks. Missing measurements remain `UNKNOWN / NOT_VERIFIED`.
- **Acceptance:** required regression and platform checks pass for the documented support scope; known blockers and false `PASS` outcomes are resolved. Report residual limitations and optional efficiency measurements honestly; missing optional benchmarks or live IDE evidence alone are not release blockers.

##### Release validation policy

Starting with v2.9.7, representative live IDE workflow validation for Cursor, Codex, Claude Code and Antigravity is OPTIONAL. For the v2.9.7 campaign its status was **DEFERRED_BY_OWNER / NOT_VERIFIED**; no live IDE workflows were run. Missing optional live IDE evidence alone does not block release readiness and must not be reported as PASS. Recommend live validation where relevant to host integration changes or major releases; making it mandatory again requires explicit owner approval.

Windows and Linux native validation are always mandatory. macOS native validation is conditional for local release readiness, assessed against actual distribution targets, the exact cumulative candidate and stronger applicable contracts. Use source and behavior analysis, not filenames, labels, or assumptions that all Unix platforms behave alike.

| Local release policy case | Applicability | Missing evidence disposition |
| --- | --- | --- |
| Windows native | REQUIRED | BLOCK |
| Linux native | REQUIRED | BLOCK |
| macOS prebuilt binary or platform-specific package | REQUIRED | BLOCK |
| macOS-specific runtime or filesystem behavior change | REQUIRED | BLOCK |
| Material macOS case-sensitivity change | REQUIRED | BLOCK |
| macOS-specific executable resolution, permissions or path handling change | REQUIRED | BLOCK |
| macOS-specific installation, rollback or adapter integration change | REQUIRED | BLOCK |
| Confirmed macOS regression | REQUIRED | BLOCK |
| Material platform-dependent behavior not established by Windows/Linux evidence | REQUIRED | BLOCK |
| Stronger applicable release contract | REQUIRED | BLOCK |
| Material macOS applicability uncertain | UNRESOLVED | BLOCK |
| No macOS trigger, with source-backed rationale | NOT_REQUIRED | DEFERRED_WITH_RATIONALE / NOT_VERIFIED |
| Optional representative live IDE workflows | NOT_REQUIRED | DEFERRED_BY_OWNER / NOT_VERIFIED |
| Contradictory platform claims and release assets | UNRESOLVED | BLOCK |

A documentation-only or test-only change does not itself require macOS; assess its actual effect alongside all other candidate changes. Any mandatory trigger takes precedence; investigate material uncertainty and keep readiness blocked until resolved. Record actual `MACOS_NATIVE`, `MACOS_REQUIRED` and `MACOS_DISPOSITION` for the exact candidate. When no trigger applies, record NOT_VERIFIED, false and DEFERRED_WITH_RATIONALE with the source-backed decision; this is not a native PASS. When applicable, run native macOS validation or record NOT_VERIFIED and block readiness. Cross-compilation, Windows/Linux results, inspection or a skipped suite cannot establish native macOS PASS.

Native adapter tests, installation and configuration correctness, skill/command/rule contracts, filesystem discovery and mapping, host-neutral compatibility, deterministic regressions, verification, independent review, security and authorization gates remain required. Preserve MSRV, packaging, installation, upgrade and rollback, and exact-candidate evidence. A local decision does not weaken the configured hosted CI/release contract, including its macOS matrix and required release assets. During the historical v2.9.7 campaign, the disposition was: Hosted GitHub Actions remain DEFERRED_BY_OWNER and their deferral is not a platform waiver. The owner subsequently enabled hosted CI for v2.9.10; the hosted release checks passed. Applicable configured hosted checks remain required, with deferral governed by the owner and never a platform waiver. See [CI architecture](ci-architecture.md) and [evaluation](evaluation.md) for evidence boundaries.

### Proposed follow-up milestones

Each milestone applies the [release validation policy](#release-validation-policy) to its own candidate. Historical release-specific macOS deferrals and ledger exceptions for [#178](https://github.com/hptbee/b3_Harness/pull/178) and [#183](https://github.com/hptbee/b3_Harness/pull/183) expired with their respective releases. Task IDs below are local to their release.

#### v2.9.8 — Reliability & Correctness Hotfix

**Historical milestone — released 2026-12-29.** The approved patch scope was reproducible defects, portable tests and accurate release instructions; new features, ledger policy changes, installation redesign, refactors and performance experiments were out of scope. The original tasks and closure criteria are retained below as historical planning records, not a claim that every planned gate passed. See the [verified release baseline](../research/validation/v2-9-9-t001-baseline-identity.md) for actual outcomes and limitations.

| Task | Work | Evidence for closure |
| --- | --- | --- |
| T001 | Reconcile the 15 reported Linux failures with the clean v2.9.7 runs | On the [release SHA](https://github.com/hptbee/b3_Harness/commit/6e0523afe25e037a76e74c4488ae7110a3fdc35f), run with 2 and 4 test threads under each temporary root (isolated, Git checkout, placeholder `.git`). Record exact cases, assertions and environment. Classify each failure as product, fixture, environment or unresolved. |
| T002 · P0 | Prevent lost concurrent configuration updates (F01) | Synchronize two writers changing distinct keys in one file. Both successful updates must survive the full read, validate and write cycle. A conflict must be explicit. Preserve comments and prior content on invalid input. |
| T003 · P0 | Resolve a verified bare Git root before searching parents (F02) | Test standalone, beneath a real checkout and beneath a placeholder `.git`. Verify the selected root and state identity. Retain ordinary worktree, invalid topology and zero-Git controls. |
| T004 · P1 | Align JSON whitespace handling with RFC 8259 (F03) | Exercise both parsers. Accept legal whitespace, reject Unicode padding outside the grammar, preserve text inside strings and keep the existing BOM and duplicate-key policies. |
| T005 · P1 | Verify paginated GitHub fix commits (F04) | Use a consistent supported page size. Mock later-page paths, renames, early termination, page limits and errors. Incomplete evidence cannot resolve a review thread. |
| T006 | Isolate test fixtures | Recheck the T001 matrix on the candidate. Keep intentional negative controls for invalid enclosing repositories. Never weaken runtime checks to make a fixture pass. |
| T007 | Check release and installation instructions | Build on [#180](https://github.com/hptbee/b3_Harness/pull/180). Check version, tag, checksums, bootstrap, upgrade and rollback against actual artifacts. Advertise only published platforms. |
| T008 | Independent regression review | For each fix, link the original failure to the corrected result and an unaffected control. Review related callers and the integrated diff. Record any remaining uncertainty. |
| T009 | Release readiness | On the frozen candidate verify Windows, Linux, applicable macOS, MSRV, packaging, context, independent review and native governance. Check the merged release SHA before publication. |

**Exit criterion.** Explain discrepancies at the case level. Where reproduction fails, document the controls and residual risk. Keep release blocked for unresolved correctness blockers, false `PASS` results or missing required evidence.

#### v2.9.9 — Execution Efficiency & Token Optimization

Start with the largest measured source of repeated work on the patched baseline. Report total cost per independently verified result, including failed attempts and retries. With zero completions, report total cost and leave the ratio undefined.

- **P0 implementation.** Begin measured test-time reduction, equivalent verification ownership, five-tier verification, parser reliability and same-base descendant review-ledger continuity in parallel. Preserve charges, exact proof and independence; avoid duplicate full tests when a required preflight covers the same identity. See [Master Plan](../research/validation/v2-9-9-master-plan.md) and [Decision 031](../research/decisions/decision-031-v2-9-9-execution-efficiency.md).
- **Owner-approved local remediation.** Extend v2.9.9 to complete review-evidence revision binding and actual verification ownership, durable integrity-validated native state backup/recovery, and matched local test parallelism experiments. Preserve original review accounting and provenance; fail closed if authentic recovery is not possible. At the time of that remediation the scope was the existing Draft PR with no release action; v2.9.9 was subsequently published after separate owner authorization. See [Master Plan](../research/validation/v2-9-9-master-plan.md).
- **Execution and context profiling.** Use opt-in, ephemeral summaries for repeated reads, redundant dispatches, parent and worker handoffs, review rounds, verification reruns and valid reuse. Separate human intervention, active time and waiting. Runtime tokens and billed cost remain `UNKNOWN` unless observed.
- **Reduce duplicate work.** Compare one change at a time using the [evaluation protocol](evaluation.md#paired-harness-efficiency-baseline-not-yet-run). Try compact handoffs, filtered events, existing CLI checks and delta review of affected consumers. Reuse evidence only with proven scope and freshness. Exercise contract, dependency, revision and working-tree drift.
- **PR Readiness Summary.** In `/b3-ship`, combine scope, verification, review, branch and provider checks for the exact base and head. Surface unresolved findings, missing evidence, deferred CI and the next safe action separately. Recheck when either revision moves. Readiness grants no permission to merge, tag or publish.
- **Review budget assessment.** Reproduce a moving integration base and shared Bugbot accounting separately. Characterize valid reuse, invalidation, charge continuity and remaining obligations before proposing changes. Keep ambiguous cases blocked. No retrospective migration or reset of the #178 ledger.
- **Earlier experiments.** Revisit v2.9.5 T004 and T005 only under [Decision 028](../research/decisions/decision-028-v2-9-5-research-closure-and-deferred-optimizations.md). Both remain deferred for production. Replay the [stale cache counterexample](https://github.com/hptbee/b3_Harness/pull/137) before accepting any reuse change.

**Exit criterion.** Retain optimizations only when matched runs show a benefit and preserve defect detection, coverage, evidence freshness, authorization and independent review. A valid outcome can be to keep the baseline.

#### v2.9.10 — Harness Self-Evaluation & Workflow Quality

Use the existing [read-only audit](../commands/b3-audit.md) and [skill evaluation criteria](evaluation.md#skill-quality-capability-detail) to examine skills, rules, commands, roles and workflows. Trace conflicting instructions to their canonical sources and check precedence before proposing consolidation.

- **Quality comparison.** Use the [matched task pilot](evaluation.md#matched-task-pilot) to compare the native host and B3. Track first-pass acceptance, missed defects, fix-induced regressions, recurrence, review rounds and total cost. Separate deterministic replay from observed agent behavior.
- **Low-priority investigations.** Carry [OBS-01 and OBS-02](../research/validation/v2-9-9-review-observations.md) from PR #148 into this milestone. Assess experimental order balance and narrow selector precision. Preserve historical v1 replay compatibility. Neither observation commits the project to an implementation.
- **Maintainability.** Apply [Decision 027](../research/decisions/decision-027-core-maintainability-structural-simplification.md) to concrete review or testing friction in `verify.rs`, `ledger.rs` and `runs.rs`. Require characterization and behavioral parity for a targeted extraction. File length alone does not justify a split.

##### Comparing proposed simplifications

- Compare current and simplified variants on the same held-out tasks in isolated workspaces. Keep mandatory checks active in both variants. Include intended triggers, near misses and valid alternatives. Have an independent reviewer assess results blind to the variant where possible.
- Recommend `KEEP`, `SIMPLIFY`, `MERGE`, `REMOVE`, `AUTOMATE` or `INVESTIGATE` for each item reviewed. Cite the supporting cases, unique behavior at risk, proposed change and how to reverse it. Sparse usage alone cannot justify removal.
- Keep recommendations separate from changes. Require human approval before promoting lessons into shared instructions. Recheck adopted changes on fresh cases for recurrence, missed defects, false positives and cost.

**Assessment and owner-approved remediation.** Preserve the initial read-only self-evaluation as historical evidence. On 2026-12-31 the owner approved the scoped implementation continuation (Master Plan v4+, Wave 6–12): correct F01–F04, add read-only native initial Ledger feasibility, safely reuse exact evidence, reduce measured avoidable workflow overhead, simplify justified canonical conflicts and compare frozen before/after candidates. Prioritize accounting and freshness; no selective material-tree approval reuse without complete dependency proof. Maintain one cumulative Draft PR and no publication until separately authorized.

**Exit criterion.** Deliver the historical assessment, scoped remediation, matched measurements, independent review and applicable exact-candidate verification; expose remaining technical and governance blockers honestly. Preserve gate strength, unique coverage and default context budget. No new runtime, standing role, persistent cache/telemetry store or unrelated feature.

**Owner-approved F10-F15 continuation.** Add native verification-claim diagnostics and bounded recovery only where exact ownership, complete termination or enforceable writer fencing, durable preservation and independent safety review are proven. Ambiguous legacy claims remain fail-closed; no manual deletion, receipt relocation, ledger reset or additional capacity. F12 diagnoses original destination identity; F11/F13 harden new-generation managed publication, F14 rejects conflicting reuse without allocation, and F15 explicitly requires both integration binaries. T018 remains mandatory.

**Owner-approved Wave 13-17 continuation.** Correct verified F05-F09 (Windows lock concurrency, exact-commit receipt, Linux native availability, alternative-input freshness, ledger preflight), and implement safe native Worktree Reuse in Ship and Research Ship. Preserve branch/run identities, ownership, reservations and evidence; reuse the directory and caches, never inherit approvals. Existing Draft PR #192, exact verification and ledger acceptance mandatory. See [Master Plan](../research/validation/v2-9-10-master-plan.md).

**Owner-approved v16 continuation (F10-F13, F16).** Complete real native recovery for supported interrupted new-generation verification, durable related-set custody and publication/cleanup fencing, independently tested crash-consistent recovery and short state-lock crash resilience. Existing ambiguous legacy reservations remain fail-closed; the original pair may be recovered only when exact destinations, complete prior writer termination or enforceable legacy fencing, reviewed recovery and preservation are proven. Reconcile all active task evidence natively per wave; retain historical charges and cap 47. No reset, manual cleanup, alternate receipt or replacement run. T018 requires the original canonical exact committed full receipt and formal ledger acceptance. Existing Draft PR #192 only; no release authorization.

**v17 corrective mapping.** Preserve the v16 static failures as historical evidence. Keep the recovery helper private under the existing verification module, retain 20 top-level guard modules and zero dependencies, and restore mandatory abandoned-claim refusal guidance. Revalidate unchanged architecture and safety gates; no completed recovery or release claim.

**Owner scope freeze (2027-01-01).** Complete the committed v17 functionality and actual CI fixes under [Master Plan v22](../research/validation/v2-9-10-master-plan.md). The preceding recovery waves are historical scope; park uncommitted v18–v21 experiments. No additional recovery, supersession, migration, lineage, supervisor, or governance architecture in v2.9.10. The release-specific Maintenance Exception permits fresh isolated verification and reviewed maintenance commits while the four historical claims remain unresolved, but preserves the predecessor, Ledger 6/47, all required tests (including owner-enabled hosted CI), independent review, and exact-candidate proof. At that checkpoint PR #192 remained open, with native status and exception acceptance distinct and no merge/tag/release authorization. The owner subsequently authorized release; PR #192 merged and v2.9.10 was tagged and published. The historical claims and Ledger 6/47 remain preserved; the release-specific exception expired with v2.9.10.

#### v2.9.11 — Developer Experience & Product Integration

| Area | Pilot or change | Evidence for adoption |
| --- | --- | --- |
| Installation (F05) | Separate shared project policy and version pins from machine-local paths. Explain binary and canonical checkout mismatches. | Attach two checkouts at different paths to the same pinned revision. Preserve user files on upgrade and rollback. Give explicit steps for tracked pointers without silently changing the Git index. |
| CLI and hooks (F06–F08) | Extend the readiness summary with actionable help, examples, exit codes and compatible JSON errors. Distinguish configured, installed, effective and live-verified states. | A new user can run a sample task, explain a missing hook or stale receipt, recover and undo the setup. Check existing scripts and unverified host states. |
| Spec → Preview → Review | Pilot an optional UI preview or API contract example before vertical slices. Tie decisions to acceptance criteria and revision. | Exercise two preview iterations, an unchanged consumer and a negative state. Replan affected slices on drift. Verify real behavior separately. Keep small unrelated changes on the fast path. |
| Project-native proof | Reuse the [T007 Vitest experiment](../research/validation/v2-9-7-vitest-evidence.md) with a real producer and consumer and the existing `b3-test-results-v1` format. | Verify the intended failure and repair. Reject ambiguous, stale, skipped, missing and zero-selected evidence. Adopt an adapter only for a demonstrated gap. |
| Recovery and diagnostics (F09–F10) | Exercise interrupted verification, lost sessions and cancellation. Evaluate shared redaction and bounded process output. | Distinguish requested cancellation from confirmed termination. Reject partial proof, preserve cleanup and surface truncation explicitly. Use synthetic sensitive data only. |

**Owner-approved v2.9.11 expanded scope (2027-01-02, 13 Waves / 48 tasks + Option C Phase 1 & Phase 2 Permanent Ledger Remediation).** [Master Plan v3](../research/validation/v2-9-11-master-plan.md) preserves Waves 1–8 (`T001`–`T023`) and `OWNER-F01`–`OWNER-F05` remediation, expands into **Wave 9** (Review Loop Optimization: incremental affected-scope resolution, finding deduplication, delta-only re-review, adaptive termination, ledger consumption optimization), **Wave 10** (Test Execution Optimization: impact-based test selection, deduplication, dependency-aware parallel planning, verification reuse, resource-aware concurrency), **Wave 11** (Agent Execution Quality: automatic continuation/blocker handling, cross-wave scheduling, scope-creep prevention, incremental checkpoint/push, evidence-based completion, stall detection), **Wave 12** (Lightweight Workflow & Handover: XS/S fast path, adaptive workflow selection, cross-agent handover, checkpoint resume, context loading optimization), and **Wave 13** (Matched evaluation, cross-workflow regression, independent cumulative review, exact final verification), and includes **Owner-Authorized Option C (`C1`–`C16`)** durable Review Ledger remediation (deterministic v1 dependency witnesses with Rust `#[path]`/`#[cfg_attr(..., path=...)]`/ancestor `macro_rules!` fail-closed hardening & selective invalidation, progress-aware bounded-reserve `mandatory_v2` capacity transitions removing the fixed 2-transition limit while enforcing the `2 * scope_default` ceiling and deterministic convergence/anti-oscillation guards, backward-compatible `mandatory_v1` archive replay, unified `CapacityDiagnostics`, and zero-spoof v2.9.10 `adaptive_policy_sha256` parity). One cumulative PR (#193); no merge/tag/release or inherited v2.9.10 exception.

**Exit criterion.** Deliver concrete, verified improvements across review/test efficiency, agent execution continuity, lightweight workflows, cross-agent handover, portable installation and hook readiness while preserving host-neutral contracts, zero Cargo dependencies, Rust MSRV 1.75, 14 commands, and static context discipline.

#### v2.9.12 — Advanced Agent Autonomy & Multi-Agent Coordination

Proposed future milestone (not implemented in v2.9.11): advanced delegation strategies, multi-agent coordination improvements, higher-level autonomy, flexible model routing, and advanced campaign coordination beyond v2.9.11. Use measured independent controls to justify adoption; preserve host-neutral contracts and existing quality gates.

#### v2.9.13 — B3 Lite & Distribution Profiles

Proposed future milestone (not implemented in v2.9.11): lightweight distribution profiles, Markdown-first adoption, installation profiles, optional native CLI adoption, and profile compatibility assessment.

### v3.0 Release Candidate → v3.0 Stable

**Stabilization & Compatibility.** Review workflow snapshots, agent configuration snapshots and revision-bound approvals against actual resume and authorization failures. A material change must invalidate the affected decision. Preserve unrelated valid evidence. Reuse current identity checks before adding stored state.

Review the integrated candidate against the original failing cases, any optional representative host workflows actually observed, and any adopted simplifications. Missing live IDE evidence alone does not block release under the [release validation policy](#release-validation-policy). Distinguish structural checks from observed behavior. Carry forward unresolved limitations and label missing measurements `UNKNOWN`.

Stabilize CLI contracts, configuration precedence, state and receipt formats, host capabilities, and migration/rollback paths from 2.x. Evaluate configuration/instruction fingerprinting only where needed for contract identity, freshness or migration, reusing existing mechanisms rather than adding a speculative subsystem. Exercise clean installs, upgrades with existing user files, interrupted migration, and rollback against release artifacts.

Validate resuming interrupted work after a same-`B3_HOME` upgrade, relevant workflow instructions, applicable `AGENTS.md`/`CLAUDE.md`, skills/rules, routing/configuration and verification requirements change. Check old run state with the newer binary, interrupted upgrade and rollback. Preserve unaffected evidence (including orchestration-only preferences); selectively revalidate affected work. Require a reproducible compatibility or freshness gap before extending version awareness or fingerprints. Full workflow or agent snapshots are not release prerequisites.

**Release gate:** ship `v3.0 Stable` only when supported contracts and migration paths are documented and tested, required checks pass on the exact candidate SHA, and zero known false `PASS` results or unresolved release blockers remain. Otherwise stay on `2.x`.

## Standing Guardrails

- Keep `b3 context measure --strict` (`telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`), `[context]` config packets, `run-check --resume-packet`, `context-cache --reuse-from`, regression tests and required platform checks in normal development; recommend optional real workflow validation as appropriate under the [release validation policy](#release-validation-policy); static byte counts never establish runtime token savings, and live host hooks (`PreCompact` / `UNKNOWN(host_owned)`) remain `NOT_VERIFIED` until executed on live hosts.
- Keep [Bugbot](../review-loop/convergence.md) optional (`off` default; preserve `auto` fallback and `required` evidence) and retain canonical domain skill boundaries (`dotnet-backend`, `nodejs-runtime`, `typescript-contracts`, etc.) per [`decision-020`](../research/decisions/decision-020-v2-1-intelligent-minimalism.md).
- Keep proprietary specs, credentials, endpoints, source code, and raw usage logs out of public fixtures.

## Deferred Work

The following remain **DEFERRED** outside the v3.0 release sequence unless supported by an approved concrete use case:

- **Multi-repository orchestration:** Current run state, worktree and merge-policy guards are single-repository scoped. Consider incremental, separately justified slices:
  - **Repository intelligence:** Read-only workspace/repository discovery, ownership, dependencies and evidence-backed relationship graphs with unknown links marked; revisit on repeated cross-repo discovery friction, with verified representative relationships and ambiguity handling.
  - **Cross-repository planning:** Master plan, shared APIs/contracts, producer/consumer ordering, repository-specific ownership, independent baselines and acceptance; revisit when an approved multi-repo use case cannot be planned reliably by current independent plans, with traced dependencies and scope evidence.
  - **Verified cross-repository handoff:** Bind source/target repository and revisions, run/attempt identities, evidence ownership/freshness and dependency; revisit when a real dependent delivery needs a trusted handoff, with stale, failed, cancelled and unauthorized handoff rejection demonstrated.
  - **Multi-repository execution:** Isolated execution, dependency-aware scheduling, independent verification/recovery and integrated checks; revisit only after verified handoff and a demonstrated coordination gap, with partial failure, cancellation and independent execution for unrelated work proven.
- **External CLI integration (historical Phase 6, [`decision-021`](../research/decisions/decision-021-v2-4-runtime-portability-defer.md)):** Retain the existing entry gate: an authorized external coding-agent CLI and unmet workflow need. A minimal capability-oriented launch/observe/cancel boundary, optional resume and provider usage could complement deterministic guards; require inspected permission, isolation, lifecycle and failure behavior before implementation. No second scheduler, workflow DSL, daemon, model gateway or standalone runtime without demonstrated need.
- **Observability platform / persistent telemetry:** Persistent or hosted infrastructure remains deferred. Consider a read-only local viewer of existing runs, tasks/dependencies, verification evidence and review ledger only if repeated operator investigation shows value and a prototype proves correct status, freshness and access boundaries without new state or default context. Keep opt-in summaries ephemeral (`runtime_tokens=UNKNOWN` unless host-provided).
- **Framework-specific skill packs.** Revisit individual requests only with a demonstrated user need, a gap in the existing skills and evidence that the proposed addition covers that gap.

See [`decision-026`](../research/decisions/decision-026-capability-assessment-validation-and-deferred-work.md) for evidence, trade-offs and conditions for revisiting these opportunities; none is scheduled or required for v3.0 Stable.

## Historical Baseline & Decisions

Version history from the `0A`/`0B` baseline and `v2.0` through `v2.9.10` (including `v2.4` **Adaptive Execution & Context Intelligence** per [`decision-022`](../research/decisions/decision-022-v2-4-adaptive-context-intelligence.md), `v2.5`–`v2.8.1` stabilization, and `v2.9` review effectiveness) is preserved in [`CHANGELOG.md`](../CHANGELOG.md), [`../research/decisions/README.md`](../research/decisions/README.md), and [`../research/validation/README.md`](../research/validation/README.md).
