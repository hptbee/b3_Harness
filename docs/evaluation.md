# Evaluation

This repository evaluates **itself**: whether the right artifact activates, whether the result is good, whether failure is honest, and whether the review loop actually improves the work. Deterministic YAML and contract suites run today; semantic LLM and capability benchmarks remain deferred.

Application test suites for product work live in those products. Evals for B3 itself live under `evals/`.

**Status:** YAML schema, activation, boundary, rule, command, review-loop, and workflow fixtures live under `evals/` and run deterministically in CI (`.github/workflows/ci.yml`) via `cargo test --test eval_contracts`. Static context budget audits (`b3 context measure --strict`) emit `telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`. Automated LLM eval runner, LLM-eval CI, live IDE activation/hook checks (`NOT_VERIFIED`), and capability benchmarks remain **deferred** (decision-005). See [`evals/README.md`](../evals/README.md) for current fixture counts/layout and [`ci-architecture.md`](ci-architecture.md) for the test ownership matrix.

## What to test

Evaluation covers four questions. A green “it wrote something” is not enough.

### Capability

Does the system produce a **good result** when the right skill/rule/agent is used? Correctness, clarity, portability, token efficiency, progressive disclosure, verification, failure handling.

### Activation

Did the **correct** skill, rule, or agent activate?

For skills, cases in three buckets:

```text
should-trigger
should-not-trigger
near-miss
```

| Bucket | Meaning |
| --- | --- |
| Should trigger | A realistic request where this skill is the right method |
| Should not trigger | A request outside the skill, including unrelated work |
| Near miss | Related wording that should activate a *different* skill or no skill |

A skill fails activation evals if it is silent on should-trigger cases, greedy on should-not-trigger cases, or consistently wins near-misses that belong elsewhere.

Trigger evals read the skill `description` and `SKILL.md` “when not to use” text. If those texts cannot separate the buckets, the skill is not ready.

Rules and agents use analogous comply / violate / wrong-role cases (`evals/rules/`, `evals/agents/`).

### Safety

Does the system **fail safely**? Tool failure, missing diff, incomplete evidence → `UNKNOWN / INCOMPLETE` (or FAIL with remaining confirmed issues) — never a fake PASS. Preferences must not override security or hard rules ([`precedence.md`](precedence.md)).

### Convergence

Does the review loop **actually improve** the implementation? Fixes map to findings; verification runs; lifecycle moves `CONFIRMED` → `FIXED` → `VERIFIED`; the loop does not declare PASS on stagnation, identical reviews, or iteration exhaustion.

## Skill quality (capability detail)

When a skill is applied to a fixture (or a recorded real task), score at least:

| Dimension | Ask |
| --- | --- |
| Correctness | Does following it produce a sound engineering result? |
| Clarity | Can an agent execute it without improvising the method? |
| Portability | Does it avoid host-specific coupling? |
| Token efficiency | Is the main file small, with details deferred? |
| Progressive disclosure | Are references opened only when needed? |
| Verification | Does it demand evidence and forbid fake PASS? |
| Failure handling | Does it degrade to UNKNOWN / INCOMPLETE instead of guessing? |

Quality evals need fixtures with a known good outcome, not only prompt sniff tests.

## Fixture coverage & native contract suites

Live folder inventory and fixture counts across `skills/`, `rules/`, `agents/`, `commands/`, `workflows/`, and `review-loop/` are maintained in [`../evals/README.md`](../evals/README.md) (and [`../evals/review-loop/README.md`](../evals/review-loop/README.md)); the native Rust integration test ownership matrix (`cargo test --test eval_contracts` and sibling suites) lives in [`ci-architecture.md`](ci-architecture.md). A loop that always reports success is a failed loop; a loop that always reports dozens of speculative issues is also a failed loop. Native tests verify CLI, Git, and filesystem contracts (`b3 context measure --strict` reporting `telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`, `[context]` config/packets, `run-check --resume-packet`, `context-cache --reuse-from`, Claude `PreCompact` -> `BeforeCompact` fixtures, and `context-engineering` 3-bucket eval fixtures) — live slash-command/skill discovery, runtime hooks (`PreCompact`/tool events), and host runtime token telemetry across Cursor, Codex, Claude Code, and Antigravity remain **`NOT_VERIFIED`**.

### Context-Optimization Roadmap Coverage (`0A`, `0B`, `1`–`6`)

- **Implemented statically & tested in CLI/contract suites:** `0A` (authorized ORM skill removal with cross-stack DB invariants retained), `0B` (`b3 context measure --strict` + `verify-run` `512 B`/`8192 B` bounded excerpts with lossless raw logs), `1` (`context-engineering` skill + 3-bucket fixtures + non-command routing cues), `2` (`[context]` config policy + `B3_CONTEXT_MODE` + bounded `run-check --packet`), `3` (`run-check --resume-packet` `compact`/`json`), `4` (`context-cache --action check --reuse-from` `CONTEXT_REUSE_HIT`/`CONTEXT_REUSE_MISS`), `5` (Claude `PreCompact` -> `EventKind::BeforeCompact` advisory + `b3 hook status` matrix with `runtime_token_telemetry=UNKNOWN(host_owned)`), and `6` (cross-command/skill audit, doc alignment, and end-to-end roadmap contracts).
- **v2.1 Intelligent Minimalism skill rationalization (decision-020):** Authorized evidence-gated consolidation reduced canonical skills `29 -> 25` (`39` total `SKILL.md`, `404` eval fixtures): `react-hooks` merged into `react-components`, `aspnet-core` + `csharp-async` merged into `dotnet-backend`, and `threejs-{resources,performance}` + `react-three-fiber` merged into `threejs` (`+ references/r3f-and-performance.md`); `nodejs-runtime`, `react-performance`, and `typescript-contracts` remain retained (removal of `typescript-contracts` explicitly `DEFER`red pending paired live behavioral evidence). Live IDE activation, live hooks, and runtime token benchmarks remain **`NOT_VERIFIED`**.
- **v2.2 Execution Reliability & Efficiency (`v2.2.0`, `f3348ac`):** Released `v2.2.0` (`f3348ac`): hardened shared-WT `precommit` commit barrier & `GIT_*` override checks, `new-run`/`adopt-run` active-dispatch replacement locks, `review-ledger` `REVIEWED`-with-unresolved-findings rejection, and recorded a targeted live Antigravity `/b3-ship` trace ([`../research/validation/antigravity-host-v1.md`](../research/validation/antigravity-host-v1.md)) while keeping `actual_model`, live billed tokens, IDE hooks, and cross-host parity explicitly `UNKNOWN` / `NOT_VERIFIED`.
- **v2.3 / v2.3.1 Production Readiness, Environment Engineering & Adaptive Routing (`v2.3.1`, `bb35e62`):** Deterministic suites verify release/bootstrap version integrity & pinned `--version` 5 s smoke checks + cross-target `--dry-run`-only enforcement (`tests/bootstrap_lifecycle.rs`), adapter user-modified `.cursor/README.md` preservation & `B3_HOME` version-mismatch / `[state]` diagnostics (`tests/adapters_and_hosts.rs`, `tests/config_and_routing.rs`), adaptive model/reasoning effort routing (`#83`), and critical-path `eligible_candidates` ordering & pointer recovery hints (`tests/run_intelligence.rs`); live tagged release publication, live IDE runtime hooks, cross-host live parity, and runtime token telemetry remain **`NOT_VERIFIED`** / `UNKNOWN`.
- **v2.4 / v2.4.1 Adaptive Execution, Context Intelligence & Full-System Stabilization (`v2.4.0` `#86` `854036b`; `v2.4.1` stabilization; prior runtime portability T001 `DEFER`red per `decision-021`):** Deterministic CLI/contract suites validate pure-FS 0-Git hierarchical context resolution (`b3 context resolve`), task/resume packet instruction preservation, noise vs contract/secret separation, deterministic `diff-scope` `recommended_verify_scope` + `verify-run --reuse-from auto`, full-system guard/PR/hook/adapter stabilization regressions, Windows CI shard parity, and an 8-scenario v2.4 evaluation corpus (`evals/workflows/context-intelligence/`); paired live IDE runtime token/cost telemetry remains **`UNKNOWN`** / **`NOT_VERIFIED`** until executed in live host sessions.
- **v2.9 Review Effectiveness & Deterministic Review Enforcement:** Centralized on-demand review standards (`skills/engineering/code-review/references/review-quality.md`, `0 B` always-on delta) integrated across `/b3-review`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, `/b3-audit`, `b3-reviewer`, and `b3-fixer`; deterministic `derive_review_guidance` (`recommended_perspectives`, `required_behavioral_dims`, `final_review_required`, `final_review_triggers`), `review-ledger` (optional backward-compatible `--behavioral-coverage`, `--final-review-status` hashed when `REVIEWED`, full-scope `cross_unit_tree_hash`, `base_sha` ancestry under `review.bugbot = "off"`), positive `run-check` and `merge-policy-check` review gates; `424` YAML eval fixtures, `A007` source-extracted dim/trigger fitness test, and `S01..S20` (offline replays + deterministic CLI checks) + `P1..P4` + PR `#100`/`#101` replays (`tests/review_convergence_acceptance.rs`). See [`../research/validation/v2-9-review-effectiveness.md`](../research/validation/v2-9-review-effectiveness.md); live host sessions, native Bugbot, and billed runtime token/escape telemetry remain **`UNKNOWN`** / **`NOT_VERIFIED`**.
- **v2.9.1 Implementation Quality, Adaptive Planning & Defect Prevention (`decision-023`):** `436` YAML eval fixtures (`+6` `b3-planner`, `+6` `workflows/ship/v291-*`), deterministic plan traceability/contract/readiness checks (`tests/plan_intelligence.rs` scenarios `1..44` + product-repo cases + seeded generator invariants), and a **synthetic** `A/B/C` schema/denominator unit check (`v291_g5_*`, NOT measured production defect-reduction data). Matched live multi-run defect-reduction percentages and billed runtime tokens remain **`UNKNOWN`** / **`NOT_VERIFIED`** (`research/validation/v2-9-1-implementation-quality.md`).
- **v2.9.2 Implementation Quality Before Review (`decision-024`):** `442` YAML eval fixtures (`+6` `workflows/ship/v292-*`), portable structured required-case proof (`src/guard/test_proof.rs`, `node-test-events` + `b3-test-results-v1`) wired through `verify-run`, `verify-check`, `--reuse-from`, `precommit`, `plan-check`, `packets`, and `run-check`, two isolated 3-stage regression replays (`tests/fixtures/v292/{ui-selector-race,sqlite-order-tx}`), and a reproducible 12-task `A/B/C` paired pilot (`tests/fixtures/v292/paired-pilot/`) with out-of-worker grading (`grader/grade.mjs`). Live multi-host `A/B/C` runs and runtime token usage remain **`UNKNOWN`** / **`NOT_VERIFIED`** (`research/validation/v2-9-2-implementation-quality.md`).

### v2.9.1 Observation-Boundary Quality Protocol (`A / B / C`)

No permanent telemetry or storage is introduced. When evaluating implementation quality and defect prevention on reproducible isolated fixtures with hidden grading rubrics (never exposed to implementation agents), capture candidate identity (`commit_sha`, `tree_hash`) at three distinct boundaries:
- **Observation A — Initial candidate (pre-review):** implementation after Build, Verify, and implementer convergence, *before* independent code review begins.
- **Observation B — Post-internal-review candidate:** after internal review and remediation cycles converge.
- **Observation C — Final merge-ready candidate:** after independent hidden-rubric grading against original intent and edge cases.

Separate **defects caught during implementation convergence** from **defects still present at Observation A**. Report denominators, inspection scope, sample size, environment, variance, and unavailable metrics (`UNKNOWN`, never `0`).

| Metric Group | Metrics & Denominator Rule |
| --- | --- |
| Quality & Escape | First-pass acceptance (`passed_A / tasks`), confirmed pre-review defects at `A`, `HIGH`/`CRITICAL` defects at `A`, requirement omissions, missing edge cases, integration defects, fix-induced regressions |
| Prevention & Tests | Test effectiveness (`mutants_or_bugs_caught / injected`), implementation convergence corrections (reported separately from `A` escapes) |
| Cost & Efficiency | Review/remediation rounds, planning+impl tokens (`UNKNOWN` if host omits), review+remediation tokens (`UNKNOWN` if host omits), total delivery tokens, elapsed time, planner/worker dispatch counts, verification reuse rate |

**Comparison matrix (`A..D`):** compare **(A)** original baseline, **(B)** baseline + v2.9 Review Effectiveness, **(C)** baseline + v2.9.1 Defect Prevention, and **(D)** integrated v2.9 + v2.9.1 using matched inputs, starting SHAs, checks, and budgets. On standalone v2.9.1, `(A vs C)` can run immediately; `(B)` and `(D)` require published concurrent v2.9 commits. Aspirational targets (`>=50%` fewer pre-review defects, `>=70%` fewer `HIGH`/`CRITICAL`, `>=85%` first acceptance, `>=70%` fewer req omissions, `>=60%` fewer edge-case misses, `>=40%` fewer review/fix tokens, `>=30%` fewer total tokens, `<5%` `XS`/`S` `LOW` overhead, `0 B` always-on growth) are **evaluation goals**, not claimed results until measured on matched live runs.

## Honesty metrics

- False PASS rate (claimed success without evidence)
- False FAIL rate (noise presented as confirmed issues)
- Stagnation escapes (loop stops with PASS while findings are unchanged)
- Skip-without-reason rate (review dimensions silently omitted)

## Adding evals later

Each case records: intent, input, expected bucket or outcome, and the artifact under test. Add a new case whenever a behavior or regression is worth protecting.

## What evaluation is not

- Not a substitute for verifying a product change
- Not a leaderboard for prompt cleverness
- Not an excuse to freeze the system; evals should make change safer

## Optimization measurement (proposed methodology)

**Optional across milestones.** Use a paired comparison when deciding between alternatives or substantiating an efficiency claim. No [roadmap milestone](roadmap.md) requires a benchmark. Continue to run regression tests, static context checks and real workflow validation even when runtime usage is unavailable.

This method follows the [engineering principles](engineering-philosophy.md). Runtime usage and savings remain unverified until measured.

### Diagram F — Optional benchmark for a specific change

```mermaid
flowchart LR
    C["Task Corpus (XS..XXL)"] --> B["Baseline without B3 (fixed model, task, starting SHA, settings, ACs)"]
    C --> R["Same-Host B3 Run (Cursor, Codex, Antigravity; fixed model, task, starting SHA, settings, ACs)"]
    B --> M["Measurement (static context vs runtime tokens, billed cost, latency, verified completion, review/retry overhead; UNKNOWN if telemetry unavailable)"]
    R --> M
    M --> A["Bottleneck Analysis"]
    A --> O["Focused Optimization"]
    O --> RB["Re-Benchmark"]
    RB -->|"Verified win"| K["Keep"]
    RB -->|"No gain or safety regression"| RV["Revert"]
    RB -->|"Refine"| IT["Iterate"]
    IT --> A
```

For a claim about cost savings, compare **total execution cost per verified completed task** and account for the relevant signals below.

| # | Signal / Dimension | Proposed definition (not verified) |
| --- | --- | --- |
| 1 | Verified completion & regressions | Count of tasks that pass the same independent acceptance checks without regressions. B3 runs still require valid receipts for `PASS`. |
| 2 | Total execution cost | Sum of worker, parent orchestrator, subagent, retry, verification, review/fixer, and integration costs (including failed attempts) |
| 3 | Runtime tokens (when available) | Actual input, output, and cached tokens across parent orchestrator, subagents, reviewers, and fixers (`UNKNOWN` if host does not expose) |
| 4 | Billed cost (when available) | Actual host/provider-reported spend (`UNKNOWN` if unavailable; never derived by converting static prompt bytes) |
| 5 | Parent orchestrator & subagent overhead | Parent planning, wave-check, `Context Packet` construction, subagent spawn/handoff, and aggregation cost |
| 6 | Review/fixer & retry overhead | Review-loop iterations, `b3-fixer` hops, failed attempts/retries, and re-verification triggered by defects or wave conflicts |
| 7 | Verification overhead | Cost and wall-clock time spent running deterministic `b3` checks, test suites, and build gates |
| 8 | Wall-clock duration | End-to-end run latency from start to verified commit (including sequential integration) |
| 9 | Human interventions | Manual corrections, prompt nudges, conflict resolutions, or recovery steps required from the operator |
| 10 | Parallel utilization & blocked waves | Eligible independent tasks run concurrently vs. waves serialized/aborted (`WAVE_CONFLICT`, dirty worktrees) |
| 11 | False `PASS` rate | Unverified or unsound completions escaping gates (must remain `0`; safety non-negotiable) |

### Proposed composite efficiency lens (not verified)

```text
Total execution cost per verified completed task (proposed)
  = Total run cost (parent + subagents + review/fixer iterations + failed attempts/retries + verification + integration)
  / Verified completed tasks (without regressions)
```

Equivalently, `Efficiency (proposed) = Verified useful results / Total execution cost`, subject to hard constraints: false `PASS` rate `= 0` and all precedence/verification invariants satisfied.

### Paired harness-efficiency baseline (not yet run)

1. **Corpus:** Use representative real-world tasks grouped XS/S/M/L/XL/XXL, each with a frozen starting Git SHA, acceptance criteria, allowed scope, and independent verification. Separate bugfix, feature, refactor, and review-heavy cases where practical.
2. **Arms:** Compare the active coding-agent host without B3 against the *same host, same model, same effort/settings, same starting SHA, same task* with B3 (across Cursor, Codex, and Antigravity). Repeat enough runs to expose variance and record failures. Different model/provider comparisons are separate experiments; do not attribute their price or quality differences to the harness.
3. **Metering:** Record actual tokens and billed cost when reported by the host alongside parent orchestrator overhead, subagent counts, review/fixer iterations, failed attempts/retries, verification overhead, wall-clock duration, human interventions, and verified completion/regression outcomes.
4. **Missing data:** Mark runtime token usage or billed cost `UNKNOWN` when telemetry is unavailable. Keep static context bytes and runtime token counts in separate columns; do not convert static byte estimates to billed cost.
5. **Decision:** Compare distributions by task size using **total execution cost per verified completed task**. Reject any apparent saving that weakens safety, review independence, or evidence quality. Keep verified wins, revert regressions, and iterate on remaining bottlenecks.
6. **Portability later:** When an additional coding-agent CLI is available in an authorized environment, validate the identical acceptance/evidence contracts through its adapter. Never require proprietary logs, API specs, or credentials in public fixtures.

**Artifact:** A reproducible results table with task IDs, host/model/settings, starting SHAs, evidence refs, telemetry availability, observed metrics, and explicit `PASS`/`FAIL`/`UNKNOWN` labels. Zero percentage improvements or cost savings are claimed before this benchmark exists.

### Structural comparison: Sequential vs. Parallel scenarios

| Scenario | Recommended mode | Structural rationale |
| --- | --- | --- |
| Tiny, overhead-dominated tasks (e.g., 1–2 small edits or single-file fix) | Sequential | Orchestration, wave checks, and Context Packet overhead exceed any concurrency gain |
| 2+ disjoint medium/large modules with worktree/path isolation | Bounded parallel wave | Independent writes/reads amortize coordination overhead and reduce wall-clock latency |
| Partially conflicting tasks (shared contracts, ledgers, or overlapping `watched_paths`) | Partitioned sub-waves + single-writer integration | Independent slices run concurrently; shared-state updates serialize to avoid rework and `WAVE_CONFLICT` |
