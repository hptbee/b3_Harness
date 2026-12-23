# B3 Harness roadmap

**Current baseline:** [`v2.9.2`](../CHANGELOG.md) is released and **v2.9.3 PRs A–D** (#108, #109, #110, #111, #112) are merged on `main`. Use [`CHANGELOG.md`](../CHANGELOG.md) for shipped release history and [`system-lifecycle.md`](system-lifecycle.md) for current component maturity.

## North star

Deliver more changes that pass independent checks on the first attempt while reducing **total cost per verified result** (implementation, review, fixes, re-verification, integration, and human intervention).

Keep the [architecture](architecture.md) host-neutral: the host runs the model and tools; Rust `b3` enforces deterministic contracts, permissions, and evidence. Preserve zero-Git paths, the dependency-free runtime, and thin adapters. Reuse existing commands, roles, and on-demand guidance before expanding the catalog.

## Path to v3.0 Stable

```mermaid
flowchart TD
    Done["Merged on main: v2.9.1 (#104) · v2.9.2 (#106, #107) · v2.9.3 PRs A–D (#108–#112)"] --> E["PR E · Core Simplification, Parse-Once & Performance"]
    E --> IA["Integration Audit"]
    IA --> RV["Real-World Validation & Targeted Benchmarks"]
    RV --> RC["v3.0 Release Candidate"]
    RC --> Q{"Release evidence complete?"}
    Q -->|Yes| S["v3.0 Stable"]
    Q -->|No| Fix["Stay on 2.x and close gaps"]
    Fix --> RV
```

### Completed on `main` (v2.9.1 – v2.9.3 PRs A–D)

| Delivered | Scope |
| --- | --- |
| **v2.9.1** (#104, `decision-023`) | Read-only `b3-planner`, deterministic `plan-check` traceability/contract/placeholder validation, `run-check` readiness guards, pre-review implementation convergence |
| **v2.9.2** (#106 `decision-024`, #107 `decision-025`) | Shared `build-method.md`, structured required-case proof (`src/guard/test_proof.rs`), 12-task `A/B/C` pilot fixtures, domain skill effectiveness & activation precision (`-48 B` always-on) |
| **v2.9.3 PRs A–D** (#108–#112) | **PR A** (#108) reliability test foundation (`tests/reliability/`); **PR B** (#109) unified evidence lifecycle & dispatch attempt identity; **PR B.1** (#110) minimal sufficient change guidance; **PR C** (#111) centralized typed lifecycle transitions; **PR D** (#112) unified canonical contracts & serialization |

### Active Milestones

#### 1. PR E — Core Simplification, Parse-Once & Performance

Move remaining duplicated parsing and transition plumbing behind existing CLI contracts without breaking behavior:
- Extract focused modules from `runs.rs`, `plan.rs`, and `verify.rs` backed by the `tests/reliability/` regression suites.
- Enforce parse-once hot paths over `CanonicalPlan` / `PlanTask` and check representative large plans for repeated parsing or repeated full-plan scans.
- Retain every optimization only when ownership, coverage, and recovery invariants remain intact.

#### 2. Integration Audit

Verify cross-PR consistency across PRs A–E before field validation:
- Confirm all guard, receipt, dispatch, review-ledger, and merge-policy boundaries agree on identity, paths, and failure recovery.
- Verify documentation, adapter parity, and CI workflows (`ci.yml`, `release.yml`) match actual CLI behavior and test targets.

#### 3. Real-World Validation & Targeted Benchmarks

Confirm remote [CI](ci-architecture.md) on the candidate SHA across Windows, Linux, and macOS, and validate live workflows on representative tasks from multiple product repositories (small fix, UI change, API/data contract, retry/concurrency case) across Cursor, Codex, Claude Code, and Antigravity.

- Distinguish local results, remote CI, and live host observations; report unsupported or untested capabilities explicitly.
- **Benchmarking is optional.** No milestone depends on a benchmark campaign, and no benchmark framework/dashboard is planned. Use the [evaluation protocol](evaluation.md#v291-observation-boundary-quality-protocol-a--b--c) (`A / B / C` observation boundaries) only when a targeted paired comparison is needed, matching starting SHAs, host/model settings, budgets, and hidden acceptance checks.
- **Evaluation hypotheses (pending live measurement, NOT claimed results):** `>= 85%` first-pass acceptance; relative to baseline, `50%` fewer pre-review defects, `70%` fewer high/critical defects, `70%` fewer missed requirements, `60%` fewer missed edge cases, `40%` fewer review/fix tokens, `30%` fewer total tokens, and `< 5%` extra elapsed time on small low-risk tasks. Missing measurements remain `UNKNOWN / NOT_VERIFIED`.

#### 4. v3.0 Release Candidate → v3.0 Stable

Stabilize CLI contracts, configuration precedence, state and receipt formats, host capabilities, and migration/rollback paths from 2.x. Exercise clean installs, upgrades with existing user files, interrupted migration, and rollback against release artifacts.

**Release gate:** ship `v3.0 Stable` only when supported contracts and migration paths are documented and tested, required checks pass on the exact candidate SHA, and zero known false `PASS` results or unresolved release blockers remain. Otherwise stay on `2.x`.

## Consolidation Candidates (Previously v2.9.4 & v2.9.5)

The earlier roadmap listed separate `v2.9.4` and `v2.9.5` minor milestones. Their concrete engineering goals remain relevant, but whether they ship as standalone minor versions or fold into the pre-v3.0 sequence is an **open owner decision**:

- **Adaptive execution tuning (formerly v2.9.4):** Tune `L0` (Direct) / `L1` (Guided) / `L2` (Coordinated) / `L3` (Critical) execution depth over existing commands, keeping authorization, verification, and independent review mandatory at every level and escalating whenever shared state or new risk appears. *Candidate disposition:* consolidate targeted fast-path/handoff tuning into **PR E / Integration Audit** unless a separate release is requested.
- **Stabilization & field validation (formerly v2.9.5):** Cross-platform CI, 4-host compatibility matrix, install/upgrade/recovery/rollback checks, and representative product-repo validation. *Candidate disposition:* already covered by **Real-World Validation & Targeted Benchmarks** and **v3.0 Release Candidate**.

## Standing Guardrails

- Keep `b3 context measure --strict` (`telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`), `[context]` config packets, `run-check --resume-packet`, `context-cache --reuse-from`, regression tests, platform checks, and real workflow validation in normal development; static byte counts never establish runtime token savings, and live host hooks (`PreCompact` / `UNKNOWN(host_owned)`) remain `NOT_VERIFIED` until executed on live hosts.
- Keep [Bugbot](../review-loop/convergence.md) optional (`off` default; preserve `auto` fallback and `required` evidence) and retain canonical domain skill boundaries (`dotnet-backend`, `nodejs-runtime`, `typescript-contracts`, etc.) per [`decision-020`](../research/decisions/decision-020-v2-1-intelligent-minimalism.md).
- Keep proprietary specs, credentials, endpoints, source code, and raw usage logs out of public fixtures.

## Deferred Work

The following remain **DEFERRED** outside the v3.0 release sequence unless supported by an approved concrete use case:

- **External CLI integration (historical Phase 6, [`decision-021`](../research/decisions/decision-021-v2-4-runtime-portability-defer.md)):** Revisit only when an authorized external coding-agent CLI has a concrete workflow need that current adapters cannot meet.
- **Observability platform / persistent telemetry:** Deferred; keep opt-in local summaries ephemeral and out of default prompts (`runtime_tokens=UNKNOWN` unless host-provided).
- **Multi-repository orchestration:** Deferred; current state, worktree, and merge-policy guards are single-repository scoped.

## Historical Baseline & Decisions

Release history from the `0A`/`0B` baseline and `v2.0` through `v2.9.2` (including `v2.4` **Adaptive Execution & Context Intelligence** per [`decision-022`](../research/decisions/decision-022-v2-4-adaptive-context-intelligence.md), `v2.5`–`v2.8.1` stabilization, and `v2.9` review effectiveness) is preserved in [`CHANGELOG.md`](../CHANGELOG.md), [`../research/decisions/README.md`](../research/decisions/README.md), and [`../research/validation/README.md`](../research/validation/README.md).
