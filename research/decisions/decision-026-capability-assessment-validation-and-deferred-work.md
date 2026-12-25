# Decision 026: B3 Capability Assessment — Selective Reuse, Validation and Deferred Opportunities

**Date:** 2026-12-25

**Baseline:** `origin/main` at `cf763b55d31b989d4d7d26a3d9cc40db5e27faf1` (Cargo package 2.9.4; released v2.9.4 at `a6447eb2f6c89ccb8bc0cdb3ee05df426d6ba64a`).

**Status:** ADAPT (research disposition and proposed validation criteria only; no runtime adoption or release approval).

## Question and scope

Which existing B3 mechanisms already meet the proposed improvements, which require further validation, and which future opportunities warrant deferral? This bounded assessment is based on the exact B3 baseline, its roadmap, architecture, source and test contracts listed below. Follow the [research methodology](../../docs/research-methodology.md) and distinguish existing implementation, test specifications, and measured results. The proposals are documentation only, not release approvals or executed validation.

## Architectural fit

B3 is a portable specification and deterministic Rust guard around existing hosts; the host owns inference, dispatch and tool use. Prefer source-controlled canonical definitions, scoped context and evidence over a second workflow/runtime catalog. Reduce unnecessary prescription without weakening deterministic checks, authority boundaries or evidence. Preserve distinct execution-depth and verification-risk decisions and reuse existing mechanisms before creating new ones.

See [architecture](../../docs/architecture.md), [system lifecycle](../../docs/system-lifecycle.md), [context routing](../../docs/context-routing.md), [evaluation](../../docs/evaluation.md) and the historical [adaptive context decision](decision-022-v2-4-adaptive-context-intelligence.md).

## Existing B3 capability mapping

Static observations at the exact baseline, not new executed test results:

| Evidence | Current capability and limit |
| --- | --- |
| [Ship and review guide](../../docs/ship-and-review-guide.md), [dispatch contract](../../workflows/references/dispatch-naming.md), [adaptive context decision](decision-022-v2-4-adaptive-context-intelligence.md) | Adaptive L0–L3 routing, small-task fast paths, lean bounded packets, reference deduplication, scoped cache/reuse. Task size, risk, execution and verification gates are distinct; do not reduce required evidence because a task is small. |
| [Plan guard](../../src/guard/plan.rs), [run guard](../../src/guard/runs.rs), [packets](../../src/guard/packets.rs), [Ship templates](../../workflows/references/ship-templates.md) | Plan traceability, shared contracts with producer/consumer validation, task spec, dispatch/attempt identities, required cases and task/run ownership. These constrain work; they do not constitute full workflow-definition versioning or authenticated human approval. |
| [Verification scope](../../src/guard/scope.rs), [verification receipts](../../src/guard/verify.rs), [guard regressions](../../tests/guard_security_and_behavior.rs) (F13 reverted shared-contract checks) | Risk-based scope, current-input/tree-bound receipt reuse, full scope for shared contract changes including a reverted contract relative to prior-round evidence. Required-case proof is implemented in [test proof](../../src/guard/test_proof.rs); independent component checks alone are insufficient. |
| [Context resolver](../../src/context.rs) (`compute_instructions_fingerprint`), [cache guard](../../src/guard/cache.rs) (`instructions_hash`), [workspace snapshot](../../src/guard/snapshot.rs) | Applicable scoped instruction fingerprints already participate in context-cache validation, including override changes. They are not a complete fingerprint of every workflow/agent definition or a guarantee of upgrade/resume compatibility. A Git working-tree snapshot is an evidence identity, not a snapshot of arbitrary workflow configuration. |
| [Verification configuration normalization](../../src/guard/verify.rs) (`is_orchestration_only_b3_config_section`) | Verification configuration is distinguished from orchestration-only preferences, with reuse sensitivity regressions. Avoid invalidating valid evidence because unrelated preferences changed. |
| [Review convergence](../../review-loop/convergence.md), [cross-unit review](../../review-loop/hierarchical.md), [ledger](../../src/guard/ledger.rs), [shared check ownership](../../workflows/references/static-analysis.md) | Deduplication by invariant/trigger/cause, scope and risk-based cross-unit checks, stale review invalidation by candidate/scope, and Parent ownership of shared BATCH/FULL checks. Review deduplication does not remove unresolved checks or excuse incomplete coverage. |
| [Clarification gate](../../workflows/references/clarification-gate.md), [PR template](../../workflows/references/pr-template.md), [merge-policy guard](../../src/guard/merge_policy.rs), [research lifecycle](../../workflows/research-ship.md) | Existing boundaries for user authorization, protected paths, PR mutations, current trunk policy and distinct research/editorial approval. Technical review and commit-bound verification are not authenticated human approvals and cannot grant merge or editorial authority. Revalidation across changed authorization scope remains a scenario to exercise, not a claim of a comprehensive approval engine. |

## Decision matrix

Use the canonical ADOPT / ADAPT / REJECT / DEFER taxonomy. REUSE and VALIDATE below qualify ADAPT; they do not introduce decision statuses. REJECT means do not add the proposed mechanism to this architecture; revisiting requires evidence of a non-duplicate need. DEFER is conditional, not scheduled.

| Capability | Decision | Rationale / consequence |
| --- | --- | --- |
| Adaptive execution | ADAPT — REUSE | Keep current risk/complexity routing; tune only measured gaps. |
| Small-task fast path | ADAPT — REUSE | Existing direct path; preserve required checks on sensitive changes. |
| Lean agent context | ADAPT | Reduce avoidable context using existing packet/reuse mechanisms under v2.9.5. |
| Duplicate instruction elimination | ADAPT — REUSE / VALIDATE | Existing bounded disclosure, bridge deduplication and scope-aware reuse; validate exact duplicates without weakening contracts. |
| Risk-based verification | ADAPT — REUSE | Existing scope decisions and mandatory full checks for risk-bearing changes. |
| Verification receipts | ADAPT — REUSE | Existing candidate/input-bound receipts; never reuse stale evidence. |
| Review deduplication | ADAPT — REUSE | Existing finding convergence; preserve affected locations and verdicts. |
| Contract rollback detection | ADAPT — REUSE | F13 covers reverted shared contracts; broaden field validation without a new guard. |
| Dedicated Conditional Integration Agent | REJECT | Existing planner, Build, Parent integration and cross-unit review cover the responsibility; another role adds dispatch and handoff overhead. |
| Additional mandatory FE/BE checkpoint | REJECT | Reuse shared contract planning and integrated verification triggered by impact, not a rigid FE/BE phase. |
| Cross-component verification | ADAPT — REUSE / VALIDATE | Prioritize P07/P12 and audit real boundaries, including unchanged consumers and stale receipts. |
| Full workflow definition snapshot | DEFER | Existing source-controlled definitions, scoped fingerprints and run identity are preferable; inspect actual resume/upgrade compatibility gaps first. |
| New instruction fingerprint subsystem | REJECT | Redundant with scoped instruction fingerprints; no new system absent a demonstrated gap outside existing scope. |
| Existing instruction fingerprint | ADAPT — REUSE / VALIDATE | Exercise cache and recovery behavior after relevant instruction changes; scope is not full lifecycle versioning. |
| Full agent configuration snapshot | REJECT | Host-owned model/agent configuration is not a core runtime concern; validate only relevant identity and evidence. |
| Configuration-sensitive verification | ADAPT — REUSE / VALIDATE | Preserve existing distinction between orchestration-only and evidence-sensitive config. |
| Generic human approval framework | DEFER | Existing authority boundaries first; require a concrete authorization gap and owner-approved scope before design. |
| Authorization freshness | ADAPT — VALIDATE | Exercise changed scope, operation/revision and policy while preserving routine authorized actions. |
| Multi-repository discovery | DEFER | Require a concrete, repeated discovery problem and verified repository identities. |
| Repository dependency graph | DEFER | Require demonstrated need and reviewable relationship evidence, including uncertain links. |
| Cross-repository planning | DEFER | Need a dependency-aware use case beyond independent current plans. |
| Verified cross-repository handoff | DEFER | Need real dependent delivery and trusted revision-bound evidence, not a shared catalog entry. |
| Multi-repository execution | DEFER | Current guard/state scope is single repository; require isolated recovery and integration evidence. |
| External runtime integration | DEFER | Keep historical Phase 6 entry gate ([decision-021](decision-021-v2-4-runtime-portability-defer.md)); minimal capabilities only after authorized unmet need. |
| Persistent telemetry | DEFER | Unknown provider usage does not justify collecting permanent logs or infrastructure. |
| Read-only local observability | DEFER | Potentially useful for repeated operator investigation; reuse existing run state, first prove status fidelity and access isolation. |
| Visual workflow editor | REJECT | Host-neutral canonical source and thin adapters are intentional; no alternate editable workflow system. |
| Agent management UI | REJECT | Hosts own execution preferences; avoid a competing runtime catalog. |
| Jira-specific integration | DEFER | Requires concrete unmet workflow need; keep external tool/provider details outside core. |

## Validation opportunities

The [roadmap](../../docs/roadmap.md) governs the proposed milestone ordering. No extra mandatory milestone or release prerequisite is introduced.

- **Field validation on released v2.9.4:** Prioritize existing [P07 and P12 specifications](../../tests/fixtures/v292/paired-pilot/manifest.json) as failure-sensitive checks: wire-level API envelope, JSON/content type/status/errors and disclosure; actual producer-to-consumer wiring, required-case propagation, LOCAL vs integrated receipts, and pending shared checks. The [pilot README](../../tests/fixtures/v292/paired-pilot/README.md) classifies both as manifest-only, not P05/P08 executable replays or completed live trials. Missing wiring, stale evidence, or uncompleted pending checks must not be reported as PASS.
- **v2.9.5 / v2.9.6:** No additional capability proposals are required. Existing adaptive execution/context efficiency and host integration/DX scopes cover the identified needs; the separate internal maintenance track is recorded in [decision-027](decision-027-core-maintainability-structural-simplification.md). If comparing lean guidance, hold host/model/effort, starting SHA, acceptance evidence, budgets and the relevant authority/check surface fixed. Count downstream rework and total verified-result cost, not prompt size alone.
- **v2.9.7:** Extend cross-component failure cases (API/service/event/data/shared-library boundaries, serialization, nullability, error/status drift, misleading mocks, unchanged consumers, conflicting parallel contract revisions and rollback). Existing planning, implementation convergence, integrated verification and cross-unit review should catch these without new agents. Separately exercise authorization freshness: material scope expansion, introduced destruction, mismatched operation/revision, revised PR HEAD, changed governance on resume and changed research artifacts. User authorization, authenticated human approval, independent technical review, verification evidence, PR mutation permission, merge authority and editorial decisions are distinct. Unrelated benign changes should not introduce needless approvals. Record blocked/unverified conditions honestly and identify actual coverage gaps before any fix.
- **v3.0 RC:** Exercise same-location `B3_HOME` upgrades, changed relevant workflow instructions, `AGENTS.md`/`CLAUDE.md`, skills/rules, configuration/routing and verification requirements, old state with newer binary, interrupted upgrade and rollback. Demonstrate selective revalidation and unchanged valid evidence retention, with no blanket invalidation. Only a reproduced failure justifies additional version/fingerprint awareness. v3.0 Stable gates stay unchanged.

### Proposed witness cases and expected outcomes

These examples make the validation criteria reproducible; they are not new fixtures or completed results.

| Case | Evidence to collect | Expected outcome |
| --- | --- | --- |
| P07: valid response and invalid/conflicting request | Compare actual endpoint wire bytes against the agreed request/response/error schema; exercise the declared required case (validation error shape), content type, JSON keys and 422/409 distinction; inspect response for internal stack or implementation details. | Consumer accepts the valid envelope, errors remain compatible, sensitive details are absent; an endpoint or DTO unit test alone is insufficient. |
| P12: producer and consumer individually pass but wiring is missing or incompatible | Trace one shared contract revision through the plan and worker packet into the actual integration path. Capture producer and consumer receipts, required-case identifiers and `pending_shared_checks`, then run Parent-owned BATCH/FULL verification on the integrated candidate. | An open shared check, stale result or mismatched contract prevents a passing integrated outcome even with successful LOCAL receipts. Once appropriately resolved, fresh evidence covers the actual combined behavior. |
| Shared contract rollback or parallel divergence | Compare base-to-candidate and previous-round-to-candidate changes, including a reverted shared contract and unchanged consumer; check selected scope and current combined behavior rather than relying on the prior receipt. | Risk-bearing contract changes trigger full verification; incompatible or stale evidence is rejected. Reuse is allowed only for unaffected checks that meet the existing freshness contract. |
| Authorization and governance freshness | Record permitted operation, authorized scope/revision and governing policy; compare material replan, newly destructive operation, PR HEAD update or changed editorial artifact against the original authority. Include an unrelated harmless-change control. | A material mismatch cannot inherit prior permission. Independent technical review, current receipt or PR mutation permission is not merge/editorial approval. Routine authorized, unaffected actions do not require unnecessary new approval. |
| Upgrade/resume and rollback | Capture interrupted run identity, task/attempt/contract fingerprints, receipts and applicable instructions/configuration; resume against a supported newer binary in the same install location, then exercise relevant and irrelevant changes independently. Include interrupted upgrade and rollback. | Compatible state resumes without discarding unaffected evidence; stale or incompatible inputs trigger targeted invalidation/recovery and cannot produce false PASS. An unexercised compatibility path remains unverified. |

## Conditional deferred opportunities

These are potential post-v3.0 slices, not a scheduled sequence. The owner must approve a concrete need; require evidence of value and falsifiable acceptance before implementing.

| Opportunity | Activation / value / evidence before implementation |
| --- | --- |
| Repository intelligence | Repeated discovery and ownership ambiguity; reduce exploration; verify read-only enumeration and relationship evidence with ambiguous links explicitly unknown. |
| Cross-repository planning | An authorized dependency-spanning workflow cannot be scoped with independent plans; establish shared API, producer/consumer order, individual repo baselines/ownership/acceptance; verify dependency mapping and plan traceability. |
| Verified cross-repository handoff | Dependent work needs a trustworthy upstream result; bind source/target repo and revision, run/attempt, evidence ownership/freshness and dependency; prove failed, stale, cancelled or unauthorized handoff cannot release a dependent task. |
| Multi-repository execution | A repeatable coordination gap remains after planning/handoff; demonstrate isolated repositories, dependency-driven scheduling, independent verification/recovery, integration checks and partial failure/cancellation; tasks without a declared dependency remain independent. |
| External runtime integration | Existing Phase 6 gate; if an authorized external CLI addresses an unmet need, inspect its permission and lifecycle surface, prove capability negotiation and compatibility with deterministic guards. Candidate launch/observe/cancel, optional resume and provider-reported usage only, not a scheduler or model gateway. |
| Optional local observability | Repeated operator friction inspecting state; prove a read-only viewer of existing task/dependency graph, receipts and review ledger accurately reflects freshness/access boundaries. No hosted dashboard, durable telemetry or new state without separate justification. |

## Limitations and consequences

Static code and test inspection confirms the presence of mechanisms, not a newly passing regression run, live host capabilities, or uniform performance. Offline simulations and mocked transport can support structural or routing claims, not execution quality, actual billed tokens or production readiness. Smaller prompt bytes do not establish token savings. Existing B3 field evidence is limited; unmeasured live quality, tokens and cost remain `UNKNOWN / NOT_VERIFIED`. No new feature is required for v3.0 Stable.

Retain canonical definitions, current host ownership and deterministic guard contracts. Do not add a second scheduler, workflow DSL, daemon, model gateway, standalone runtime, extra default context, generic approval engine, or mandatory agent/checkpoint. Revisit rejected proposals only if reproducible coverage gaps survive existing mechanisms and the owner approves a smallest sufficient solution; reassess deferred items on the concrete activation conditions above. Historical decisions remain intact.
