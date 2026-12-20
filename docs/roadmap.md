# B3 Harness roadmap

**Main includes v2.8.1.** The v2.9 audit and stabilization work is in progress.

## North star

Reduce the context, waiting time, retries and manual intervention needed to deliver verified work. Preserve correctness, permissions and independent review. B3 handles deterministic checks in Rust. The host runs the model and tools.

This is the canonical plan. The [architecture](architecture.md) describes how B3 works and the [system lifecycle](system-lifecycle.md) tracks current maturity. Future versions remain planning milestones. A milestone can be combined with another or closed without shipping a feature.

## Delivery phases

```mermaid
flowchart TD
    R["v2.4.5 · Review intelligence"] --> S["v2.5 · Simplification"]
    S --> A["v2.6 · Adaptive autonomy"]
    S --> C["v2.7 · Context and recovery"]
    S --> O["v2.8 · Task orchestration"]
    A --> V["v2.9 · Audit and stabilization"]
    C --> V
    O --> V
    V --> Q{"Ready to release?"}
    Q -->|Yes| G["v3.0 · Stable harness"]
    Q -->|No| F["Stay on 2.x and resolve gaps"]
    F --> V
```

The v2.6–v2.8 work can proceed in parallel from the same verified v2.5 revision. Coordinate changes to shared files and contracts. Evaluate each change separately, integrate only the changes worth keeping, then check their combined behavior in v2.9.

### v2.5 — Simplification, optimization and cleanup

Start with a small, low-risk fix in Cursor. Trace the instructions, files, dispatches and checks it actually needs. Audit rules, skills, commands, agents and workflows for duplicate decisions, especially where Rust already supplies a result and a reason.

- Keep one owner for each requirement. Move examples and infrequent procedures to on-demand references. Remove redundant reads, handoffs and artifacts where the remaining path preserves the same guarantees.
- Check whether verification scope reflects the impact of a change. Compare ordinary documentation at the 800/801-line default size boundary with a one-line change to reviewer instructions. Preserve full checks for critical risk, manifest and configuration changes, shared contracts, cross-boundary changes, required CI and uncertain scope.
- Exercise the review loop with a defect exposed by an earlier fix. Allow targeted inspection of unchanged code when new evidence warrants it. Preserve coverage, snapshot freshness, review budgets and the distinction between a late discovery and a regression.

**Done when** a representative small change takes fewer steps, regression cases still catch missing evidence and high-risk changes retain the required review. Record what was removed and the checks that cover it.

### v2.6 — Adaptive autonomy

The existing `inline`, `notes` and `detailed` modes set brief depth. Agents choose investigation order and permitted tools within acceptance criteria, authorization, verification and review gates. New evidence can promote a task to detailed guidance and specialist review. Routing and `--inherit` use the existing native configuration and evidence contracts.

See the [validation record](../research/validation/v2-6-adaptive-autonomy.md) for representative cases, local context measurements and confirmed Codex observations.

### v2.7 — Context and memory management

Use existing task packets, `run-check --resume-packet` and `context-cache` to carry decisions and references to long logs across sessions. Keep short tasks free of unnecessary summaries. Preserve original requirements, local instructions, source evidence, ownership and open findings independently of any summary.

**Done when** an interrupted task resumes with its constraints and outstanding work intact, changes to watched inputs invalidate stale evidence, and a short task can finish without an extra memory step.

### v2.8 — Intelligent orchestration

Choose inline, sequential or parallel work based on dependencies, risk, available isolation and the cost of handing work off. Consider worker startup, waiting, retries and integration when deciding whether to dispatch. Keep independent reviewers where required.

The existing guards now report the current admission from the first partition and recheck configured capacity under the dispatch lock. Recompute the queue as evidence and integrated outputs become available. Keep eligible trivial work inline and serialize only the operations that share a mutable resource.

See the [v2.8 validation record](../research/validation/v2-8-intelligent-orchestration.md) for baseline behavior, test coverage and the boundary between native and host evidence.

### v2.8.1 — Daily command optimization

Tighten the six most-used commands (`b3-ship`, `b3-research-ship`, `b3-pr-resolve`, `b3-review`, `b3-refactor`, `b3-audit`) around reuse, read-only boundaries, and consistent stage/identity guards (`F07`, `F08`) without adding commands, configuration fields, or always-on context.

See the [v2.8.1 validation record](../research/validation/v2-8-1-daily-command-optimization.md) for root causes, static before/after measurements, test evidence, and remaining live-host limitations.

### v2.9 — Full system audit and stabilization

Recheck historical failures and the combined v2.6–v2.8 changes. Exercise real workflows on Cursor first, then Codex, Antigravity and Claude Code. Record which capabilities were observed on each host and which remain unverified. Check installation, checksums, version selection, upgrades, rollback and preservation of user files on supported platforms.

See the [v2.9 review effectiveness validation record](../research/validation/v2-9-review-effectiveness.md) for the shared `review-quality.md` standard, deterministic `derive_review_guidance` / `review-ledger` / `run-check` / `merge-policy-check` enforcement (`G1`–`G4`), `S01..S20` + `P1..P4` regression corpus, PR `#100`/`#101` replays, static context byte counts, and remaining live-host boundaries.

**Done when** release blockers are resolved, the compatibility matrix distinguishes live runs from fixtures, and the release candidate has reproducible install, upgrade and rollback evidence for its advertised targets.

### v3.0 — Stable adaptive engineering harness

Document the supported CLI, configuration precedence, state and evidence formats, host limits and migration path from 2.x. Include recovery instructions for interrupted runs and a tested rollback path.

**Release when** the supported contracts are stable, required checks show no false `PASS` or unresolved blockers, and the migration and release artifacts have been verified. Continue on 2.x if those conditions are unmet.

## Checks across milestones

- Keep `b3 context measure --strict`, relevant regression tests, platform checks and real workflow validation in the normal development cycle. A static byte count cannot establish runtime token use or cost.
- Keep [Bugbot](../review-loop/convergence.md) optional. Prioritize the Cursor integration when available, including single dispatch and reuse on an unchanged target. The default stays `off`. Preserve the fallback for `auto` and the required evidence for `required`.
- **Benchmarking is optional.** No milestone depends on a benchmark run. There is no planned benchmark release, command, framework or dashboard. Use the [evaluation method](evaluation.md#optimization-measurement-proposed-methodology) when a specific tradeoff warrants comparison. Report host usage when available, mark missing values `UNKNOWN` and make savings claims only with supporting measurements.
- Prefer removing duplication before adding infrastructure. Keep proprietary specifications, credentials, endpoints, source code and usage logs out of public fixtures.

## Deferred work

### Phase 6 — External CLI integration

The historical Phase 6 decision remains **DEFERRED** under [decision-021](../research/decisions/decision-021-v2-4-runtime-portability-defer.md), outside the version sequence above. Revisit only when an authorized external coding-agent CLI has a concrete workflow need that current adapters cannot meet.

1. Define the smallest capability boundary for that workflow. Keep host-specific code and credentials outside the canonical core. Check permissions, unsupported capabilities, cancellation and failure handling with a public test adapter.
2. Confirm the workflow on the real host before claiming support. Check resume and usage reporting where available. Consider a standalone runtime only if an unmet requirement and demonstrated benefits justify its maintenance and security costs.

## Current baseline (implemented vs. planned / unverified)

The [changelog](../CHANGELOG.md) covers shipped changes. The following baseline summarizes capabilities implemented through v2.5 (subsequent v2.6–v2.8.1 releases are tracked in `CHANGELOG.md`).

| Area | Current behavior |
| --- | --- |
| Execution | The Rust CLI handles guards, config, routing decisions, context measurement, PR checks, adapter sync and installation. The host executes the ship and review workflows, with an explicit `XS`/`S` low-risk fast-path in [`ship.md`](../workflows/ship.md), [`feature-implementation.md`](../workflows/feature-implementation.md), and [`problem-solving`](../skills/engineering/problem-solving/SKILL.md). |
| Context | `[context]` sets packet budgets. `run-check --resume-packet` restores task context and `context-cache --action check --reuse-from` validates cross-run reuse. `verify-run` limits excerpts to 512 B per line and 8192 B total while preserving raw logs. |
| Verification | `recommend_verify_scope_with_delta` separates ordinary docs/assets (remaining `scoped` even past 800 lines) from behavioral instruction/harness contracts (`full`), preserves mandatory CI triggers (`.github/workflows/*.{yml,yaml}`), and reuses fresh matching receipts. |
| Measurement | `b3 context measure --strict` reports `telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`. The Claude `PreCompact` mapping provides an advisory. Hook status reports `runtime_token_telemetry=UNKNOWN(host_owned)`. |
| Review | [Review intelligence and convergence](../review-loop/convergence.md) tracks the initial snapshot, targeted unchanged-code inspection when prior fixes unmask pre-existing defects, unchanged-target reuse, root causes, and optional Bugbot evidence (`off` default). v2.9 adds shared [`review-quality.md`](../skills/engineering/code-review/references/review-quality.md), deterministic review guidance (`recommended_perspectives`, `required_behavioral_dims`, `final_review_triggers`), positive review gates, and full-scope `cross_unit_tree_hash` invalidation ([validation record](../research/validation/v2-9-review-effectiveness.md)). |

Live IDE hooks, cross-host behavior and Cursor Bugbot execution remain `NOT_VERIFIED` unless demonstrated on the relevant host. CLI tests and offline replay cannot establish billed usage or runtime savings.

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
