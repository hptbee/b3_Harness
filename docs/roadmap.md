# B3 Harness roadmap

**[v2.9.0](../CHANGELOG.md) is the baseline for this plan.** Review Effectiveness and the audit fixes are on main. [PR #104](https://github.com/hptbee/b3_Harness/pull/104) tracks the v2.9.1 candidate. Later milestones describe planned work. Use the changelog for shipped versions and the [system lifecycle](system-lifecycle.md) for current maturity.

## North star

Deliver more changes that pass independent checks on the first attempt. Count the **total cost per verified result**, including failed attempts, review, fixes, re-verification, integration and human intervention. A cheaper build that shifts work into review misses the goal.

Keep the [architecture](architecture.md) host-neutral. The model reasons about intent and implementation. Rust enforces deterministic contracts, permissions and evidence. The host runs tools and sessions. Preserve zero-Git paths, the dependency-free runtime and thin adapters. Reuse existing commands, roles and on-demand guidance before expanding the catalog.

## Delivery phases

```mermaid
flowchart TD
    R["v2.9.0 · Review effectiveness"] --> P["v2.9.1 · Plan and prevent defects"]
    P --> A["v2.9.2 A · Implementation"]
    P --> B["v2.9.2 B · Domain guidance"]
    A --> I["Check both changes together"]
    B --> I
    I --> C["v2.9.3 · Core reliability"]
    C --> E["v2.9.4 · Adaptive execution"]
    E --> V["v2.9.5 · Stabilization and field validation"]
    V --> Q{"Release evidence complete?"}
    Q -->|Yes| S["v3.0 · Stable contracts"]
    Q -->|No| F["Stay on 2.x and close the gaps"]
    F --> V
```

### v2.9.1 — Plan and prevent defects

Use the read-only planner for ambiguous requirements, cross-module work and material risk. Reuse a sound plan for clear tasks. The parent owns approval and writes. Map declared requirements and invariants to tasks, owners, dependencies and observable acceptance checks. Verify the wiring from the user's goal back to the implementation.

**Exit evidence.** Exercise Ship and Research Ship through retry, worker exit, changed inputs and resume. Check that an invalid producer blocks its dependents while independent tasks remain eligible. Confirm what each host actually enforces for read-only work. Prioritize restoring remote CI now. Close release blockers and record local and remote results separately against the final commit.

### v2.9.2 — First-pass implementation quality

Run two PRs in parallel from the same verified baseline, with separate ownership and fixtures. PR A owns the implementation workflow and measurement definitions. PR B owns domain guidance and examples. Agree on the handoff before editing shared references. Reuse the same acceptance checks in Ship, Research Ship, Verify and Debug. Give Review and Review Loop the original intent and evidence so they can check the result independently. Evaluate each PR alone, then repeat the same checks on the integrated tree.

| Track | Work and acceptance evidence |
| --- | --- |
| **A · Implementation effectiveness** | Turn acceptance criteria and likely failure modes into executable checks. Trace callers, consumers and shared state. For a defect, show the check failing before the fix and passing after it. For risky changes, exercise boundaries, recovery and an unaffected sibling. Verify real integration before independent review. |
| **B · Domain engineering** | Refine existing JavaScript, TypeScript, React and Three.js guidance. Select patterns from the reference repositories only when a project case justifies them. Record provenance. Pair a trigger with a near miss and an executable example, such as a contract mismatch, stale React effect or missing GPU resource cleanup. Load references on demand and preserve the always-on budget. |

**Exit evidence.** Replay a small fix and a cross-module change. Show that a seeded defect is caught before independent review, the clean control passes, and unrelated tasks avoid extra guidance. Record regressions introduced by fixes separately from defects present in the initial candidate.

#### Start measuring with v2.9.2

Offer an opt-in local summary from existing run evidence. Keep the data on the machine and out of the default prompt. Exclude code, prompts, credentials and raw logs. Use the [evaluation method](evaluation.md#optimization-measurement-proposed-methodology) and three observations of the same task.

| Snapshot | What to record |
| --- | --- |
| A · After build and verification, before independent review | Pin the candidate tree or equivalent input/output snapshot. Count defects caught during implementation separately from confirmed defects still present. Record first-pass acceptance against independent checks. |
| B · After internal review and fixes | Record review rounds, confirmed root causes, regressions introduced by fixes, retry counts and time spent on review, remediation and re-verification. |
| C · Final independent grading | Check the original intent and held-out cases. Record escaped defects, verified completion, total elapsed time and human interventions. |

Keep task counts, risk and scope alongside the results. Track phase durations, dispatches, handoffs and verification reuse (hits / eligible checks). Report host-provided tokens and billed cost for implementation, review and fixes, and the complete run. Use `UNKNOWN` for missing observations. Keep failed attempts in the cost numerator and report completion rates alongside cost.

### v2.9.3 — Core reliability and simplification

Start with evidence ownership and the boundaries where guards disagree. Move one responsibility at a time behind existing CLI contracts. Preserve behavior with regression fixtures before extracting modules from `runs.rs`, `plan.rs` or `verify.rs`.

1. **Bind proof to an attempt.** Extend existing receipts with run, task and attempt identity, plan and input/output fingerprints, verifier and result. Define reuse and invalidation in one place. A timestamp alone cannot prove ownership. Revoke stale proof transitively and retain unaffected work. Keep one evidence history.
2. **Make transitions explicit.** Give task, dispatch, review and verification separate typed states. Centralize the conditions for claiming work, accepting results, exiting, retrying and completing. Expired attempts lose write access. Completion requires fresh evidence and the applicable independent review.
3. **Parse once.** Keep Markdown for intent and design. Define a strict grammar for control fields and extend the existing `CanonicalPlan` and `PlanTask` types. Validation, scheduling, packets, fingerprints, dispatch and verification must agree on identity and paths. Reject unsupported input before persisting state. Every accepted record must survive reload.
4. **Test sequences and boundaries.** Extend seeded property tests to model retry, cancellation, replan, resume and concurrent claims. Fuzz parser boundaries and use targeted mutation checks to prove sensitive tests fail. Keep failing seeds as regression cases. Prefer existing tooling and justify any test-only dependency separately.

**Exit evidence.** Replay same-second retries, input drift across a dependency chain, overlapping writers and path round trips across platforms. Show that no two workers hold conflicting exclusive claims, stale evidence cannot authorize completion, and a failed operation leaves a recoverable run. Check representative large plans for repeated parsing or repeated full-plan scans.

### v2.9.4 — Adaptive execution and efficiency

Tune the existing fast path, guidance depth and dispatch policy. Choose the least expensive safe approach by uncertainty, risk, dependencies, isolation and integration cost. These internal levels reuse existing commands. Authorization, mandatory verification and independent review apply at every level.

| Situation | Execution choice |
| --- | --- |
| L0 · Direct · clear, bounded and low risk | Work inline, run focused checks and retain the existing lightweight review. |
| L1 · Guided · a local behavior change | Use a short plan, executable acceptance checks and review appropriate to the risk. |
| L2 · Coordinated · multiple owners or dependencies | Dispatch independent work only when it repays startup, waiting and integration costs. Verify the combined result. |
| L3 · Critical · authentication, concurrency or data integrity | Analyze failure modes, isolate writes, exercise recovery and require independent review. |

Reassess when new evidence changes the risk. A one-file edit that touches shared state can require escalation. Reuse fresh decisions, receipts and review coverage. Send workers the objective, constraints, dependencies, open findings and pointers to relevant evidence. Keep the default handoff focused on the outcome, residual risks and decisions requiring the user. Leave detailed guard output available for diagnosis.

**Exit evidence.** Compare a routine fix, a task that escalates and an interrupted multi-worker run. Check repeated reads, dispatch overhead, wait time and total cost. Retain an optimization only when it preserves coverage, ownership and recovery.

### v2.9.5 — Stabilization and real-world validation

Confirm remote [CI](ci-architecture.md) on the candidate SHA across Windows, Linux and macOS. Distinguish local results, remote checks and live host observations. Exercise permissions, discovery, dispatch, interruption and recovery in Cursor, Codex, Claude Code and Antigravity. Report unsupported or untested capabilities explicitly.

Validate the workflow on representative tasks from multiple product repositories. Include a small fix, a UI change, an API or data contract and a retry or concurrency case. For any savings claim, match starting commits, host and model settings, budgets and independent acceptance checks. Use v2.9.0 to isolate the effect of later changes and the same host without the harness for claims about overall savings. Report sample sizes, variation and failed runs.

**Evaluation goals, pending measurement.** Aim for at least 85% first-pass acceptance. Relative to the stated baseline, target 50% fewer pre-review defects, 70% fewer high or critical defects, 70% fewer missed requirements, 60% fewer missed edge cases, 40% fewer review and fix tokens and 30% fewer total tokens. For small low-risk tasks, aim for less than 5% extra elapsed time against the same host alone. These are hypotheses for paired comparisons. A missing measurement leaves that claim unverified.

**Exit evidence.** Publish a compatibility matrix, unresolved limitations and reproducible install, upgrade, recovery and rollback checks for advertised targets. Separate measured improvements from expectations. A benchmark is optional. Evidence is required for every claimed saving.

### v3.0 — Stable adaptive engineering harness

Stabilize the CLI, configuration precedence, state and receipt formats, host capabilities and migration path from 2.x. Exercise clean installs, upgrades with existing user files, interrupted migration and rollback against the release artifacts.

**Release when** supported contracts and migration paths are documented and tested, required checks pass on the exact candidate, and there are no known false `PASS` results or unresolved release blockers. Stay on 2.x while those conditions remain unmet.

## Checks across milestones

- Keep `b3 context measure --strict`, relevant regression tests, platform checks and real workflow validation in the normal development cycle. A static byte count cannot establish runtime token use or cost.
- Keep [Bugbot](../review-loop/convergence.md) optional. Prioritize the Cursor integration when available, including single dispatch and reuse on an unchanged target. The default stays `off`. Preserve the fallback for `auto` and the required evidence for `required`.
- **Benchmarking is optional.** No milestone depends on a benchmark run. There is no planned benchmark release, command, framework or dashboard. Use the [evaluation method](evaluation.md#optimization-measurement-proposed-methodology) for small paired comparisons when a specific decision warrants one.
- Prefer removing duplication before adding infrastructure. Keep proprietary specifications, credentials, endpoints, source code and usage logs out of public fixtures.

## Deferred work

### Phase 6 — External CLI integration

The historical Phase 6 decision remains **DEFERRED** under [decision-021](../research/decisions/decision-021-v2-4-runtime-portability-defer.md), outside the version sequence above. Revisit only when an authorized external coding-agent CLI has a concrete workflow need that current adapters cannot meet.

1. Define the smallest capability boundary for that workflow. Keep host-specific code and credentials outside the canonical core. Check permissions, unsupported capabilities, cancellation and failure handling with a public test adapter.
2. Confirm the workflow on the real host before claiming support. Check resume and usage reporting where available. Consider a standalone runtime only if an unmet requirement and demonstrated benefits justify its maintenance and security costs.

## Current baseline (implemented vs. planned / unverified)

This snapshot covers the v2.9.0 baseline. The [changelog](../CHANGELOG.md) tracks subsequent releases.

| Area | Current behavior |
| --- | --- |
| Execution | The Rust CLI handles guards, config, routing decisions, context measurement, PR checks, adapter sync and installation. The host executes the ship and review workflows, with an explicit `XS`/`S` low-risk fast-path in [`ship.md`](../workflows/ship.md), [`feature-implementation.md`](../workflows/feature-implementation.md), and [`problem-solving`](../skills/engineering/problem-solving/SKILL.md). |
| Context | `[context]` sets packet budgets. `run-check --resume-packet` restores task context and `context-cache --action check --reuse-from` validates cross-run reuse. `verify-run` limits excerpts to 512 B per line and 8192 B total while preserving raw logs. |
| Verification | `recommend_verify_scope_with_delta` separates ordinary docs/assets (remaining `scoped` even past 800 lines) from behavioral instruction/harness contracts (`full`), preserves mandatory CI triggers (`.github/workflows/*.{yml,yaml}`), and reuses fresh matching receipts. |
| Measurement | `b3 context measure --strict` reports `telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`. The Claude `PreCompact` mapping provides an advisory. Hook status reports `runtime_token_telemetry=UNKNOWN(host_owned)`. |
| Review | [Review intelligence and convergence](../review-loop/convergence.md) tracks the initial snapshot, targeted unchanged-code inspection when prior fixes unmask pre-existing defects, unchanged-target reuse, root causes, and optional Bugbot evidence (`off` default). v2.9 adds shared [`review-quality.md`](../skills/engineering/code-review/references/review-quality.md), deterministic review guidance (`recommended_perspectives`, `required_behavioral_dims`, `final_review_triggers`), positive review gates, and full-scope `cross_unit_tree_hash` invalidation ([validation record](../research/validation/v2-9-review-effectiveness.md)). |

Live IDE hooks, cross-host behavior and Cursor Bugbot execution remain `NOT_VERIFIED` unless demonstrated on the relevant host. CLI tests and offline replay cannot establish billed usage or runtime savings.

## Milestone records

The entries below preserve design history and validation references. Consult the changelog for release status.

### v2.5 — Simplification, optimization and cleanup

Consolidated repeated guidance and introduced a small-change fast path. Preserve the 800/801-line documentation boundary, full checks for behavioral changes and targeted review when fixes reveal earlier defects.

### v2.6 — Adaptive autonomy

The existing `inline`, `notes` and `detailed` modes set brief depth. Agents choose permitted methods within authorization, verification and review gates. See the [v2.6 validation record](../research/validation/v2-6-adaptive-autonomy.md).

### v2.7 — Context and memory management

Task packets, `run-check --resume-packet` and `context-cache` carry constraints, evidence and open work across sessions. A change to a watched input invalidates affected evidence.

### v2.8 — Intelligent orchestration

Dispatch checks enforce capacity under the reservation lock. The queue changes as evidence and integrated outputs become available. The [v2.8 validation record](../research/validation/v2-8-intelligent-orchestration.md) distinguishes native checks from host behavior.

### v2.8.1 — Daily command optimization

The [v2.8.1 validation record](../research/validation/v2-8-1-daily-command-optimization.md) covers reuse, read-only boundaries and stage and identity checks for daily workflows.

### v2.9 — Full system audit and stabilization

The [v2.9 review effectiveness validation record](../research/validation/v2-9-review-effectiveness.md) covers the shared review standard, deterministic gates, regression cases, PR replays and live-host limitations.

### Implementation history through v2.5

- **Context work (0A, 0B, 1–6)** introduced bounded log excerpts, context routing, packet limits, resume, cache reuse, compaction advice and contract checks.
- **v2.1 Intelligent Minimalism** (`decision-020`) consolidated the skill catalog to 25 canonical skills, including the merged `dotnet-backend` guidance. `nodejs-runtime` and `typescript-contracts` remain separate.
- **v2.2 Execution Reliability & Efficiency** (`f3348ac`) hardened shared-worktree commit barriers, run ownership and ledger checks. See the [Antigravity trace](../research/validation/antigravity-host-v1.md) for the scope of live validation.
- **v2.3 / v2.3.1 Production Readiness** added release integrity checks, adapter safeguards, critical-path ordering and adaptive model and effort routing.
- **v2.4 / v2.4.1 Adaptive Execution & Context Intelligence** (`decision-022`) added hierarchical instructions, verification scope recommendations and receipt reuse, followed by stabilization. See the [validation record](../research/validation/v2-4-adaptive-context-eval.md).
- **v2.4.5 Review Intelligence & Convergence** (#91) added coverage and finding history, cross-stage review reuse, optional native Bugbot integration and offline regression cases.
- **v2.5 / v2.5.1 Simplification, Optimization & Stabilization** (#93) added an `XS`/`S` low-risk fast-path (decoupled from `review.bugbot` `off|auto|required`, enforcing `diff-scope` before verification and self-contained `B3_HOME` resolution across product/global installs), simplified command/workflow prose (run `b3 context measure --strict` or see [`CHANGELOG.md`](../CHANGELOG.md) for exact static file byte totals; `runtime_tokens=UNKNOWN`), fixed the `800`/`801`-line ordinary doc vs behavioral-instruction verification scope boundary with recursive `.b3/`/`workflows/` manifest freshness and gitignored `.b3/config.toml` digest checks, hardened duplicate-key JSON rejection at trusted boundaries, and gated release publication on exact-SHA verification with SHA-pinned GitHub Actions.

### v2.9.1 — Implementation quality, adaptive planning and defect prevention

Runs in parallel with ongoing v2.9 review-effectiveness and audit stabilization (`decision-023`). Adds dedicated read-only `b3-planner` (`spec-only`, `plan-only`, `spec+plan`) on the existing `planning` route, deterministic `plan-check` traceability/contract/placeholder validation and `run-check` readiness guards, deeper canonical engineering/domain skills (spec deltas, goal-backward planning, pre-mortem failure ownership, design-for-correctness, adaptive test-first/sensitivity/mutation/property guidance), and lightweight pre-review implementation convergence (`MISSING|PARTIAL|CONTRADICTS|UNREQUESTED|UNVERIFIED`) with zero always-on context growth. See [`../research/validation/v2-9-1-implementation-quality.md`](../research/validation/v2-9-1-implementation-quality.md).
