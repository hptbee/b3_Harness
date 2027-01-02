# Evaluation

B3 evaluates whether the right artifact activates, whether the result meets requirements, how failures are reported and whether review improves the work. Deterministic contracts, manual pilots and controlled experiments answer different questions.

Application test suites for product work live in those products. Evals for B3 itself live under `evals/`.

Run `cargo test --locked --test eval_contracts` for the YAML schema, activation, boundary, rule, command, review-loop and workflow fixtures. The [CI workflow](../.github/workflows/ci.yml) includes these checks. Hosted Actions were `DEFERRED_BY_OWNER` for v2.9.6 and [v2.9.7](../CHANGELOG.md). Static context budget audits (`b3 context measure --strict`) emit `telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`. Automated LLM evaluation and capability benchmarks remain deferred (decision-005). Live IDE activation and hook checks remain `NOT_VERIFIED`. Under the [release validation policy](roadmap.md#release-validation-policy) effective v2.9.7, representative live IDE workflow validation is OPTIONAL / DEFERRED_BY_OWNER / NOT_VERIFIED for the v2.9.7 campaign, while Windows/Linux native and applicable macOS platform validation and native adapter validation remain mandatory. See the [fixture inventory](../evals/README.md) and [test ownership matrix](ci-architecture.md).

## Reported live implementation evidence

The [v2.9.4 Antigravity pilot](../research/validation/v2-9-4-antigravity-pilot-results.md) records six live implementation attempts on three matched starter tasks (one repetition per arm): Native 2/3 and B3 3/3 hidden-graded task passes, with B3 observed before independent review. All candidates passed public tests. This is a descriptive smoke pilot only: the full Ship lifecycle and matched observation boundaries are incomplete, filesystem isolation was partial, and actual subagent model/effort and runtime cost are unknown. The updated report includes observed B3 pre-review spans of 95–183 s (mean 130 s) and verification receipt durations of 260–263 ms. Native start times are unknown and sessions overlapped; no matched end-to-end latency or speedup is established. It does not replace deterministic regression evidence or establish a controlled harness-efficiency baseline.

## Public review comparison and blind trial

The [v2.9.6 pilot report](../research/validation/v2-9-6-pilot-results.md) separates two experiments.

- **Public reviewer-only comparison** — all six pairs tied on the predefined outcomes. Each arm found 4/4 seeded root causes and correctly classified the two clean controls within the tested scope. The comparison did not measure implementation or remediation rounds.
- **Blind trial** — each of the three experiments assigned eight cases per arm. None were attempted because the team could not verify isolation of the answer keys. First-pass acceptance, defect escapes, review-round reduction and comparative cost remain unknown. Keep public results separate from those missing observations.

## v2.9.7 public implementation comparison

The [extension pilot](../research/validation/v2-9-7-extension-pilot-results.md) matched 25 public fixture commands across frozen arms and observed eight nonblind implementation attempts. Both arms accepted 4/4 attempts; the 28/28 independent oracle controls establish the tested distinctions, not a statistically demonstrated improvement in first-pass quality. Separate reviewer-only, matched remediation and full lifecycle comparisons were not executed; review-round reduction, defect recurrence, escapes, runtime tokens, cost and latency remain UNKNOWN. Actual deterministic release validation is recorded in [PR #178](https://github.com/hptbee/b3_Harness/pull/178) and is not a controlled efficacy trial.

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

### Current Deterministic & Validation Coverage

See the [changelog](../CHANGELOG.md), [validation records](../research/validation/README.md) and [decision-020](../research/decisions/decision-020-v2-1-intelligent-minimalism.md) for historical milestones and per-release results. The repository covers the following areas.

- **Static & schema contracts (`tests/eval_contracts.rs`, `b3 context measure --strict`):** `476` YAML fixtures (`evals/README.md`) covering canonical domain skills (including `dotnet-backend`, `nodejs-runtime`, `typescript-contracts`), strict static context caps (`runtime_tokens=UNKNOWN`), `skills/**` relative Markdown link integrity, bucket/owner/`preferred_skill` consistency, and deterministic domain behavioral discriminators (`decision-025`).
- **Deterministic CLI, guard, reliability & adapter suites (`cargo test`):** `13` Rust integration test binaries (including `tests/reliability/` single-owner submodules for parser roundtrips, seeded state-machine sequences, and concurrency/sensitivity from v2.9.3 PRs A–E), structured required-case proof (`src/guard/test_proof.rs`, `decision-024`), isolated 3-stage regression replays (`tests/fixtures/v292/`), and the paired pilot harness (`tests/fixtures/v292/paired-pilot/`).
- **Explicitly unverified (`UNKNOWN / NOT_VERIFIED`):** live slash-command/skill auto-discovery, live IDE hook execution, host-owned compaction (`UNKNOWN(host_owned)`), Cursor Bugbot runtime, multi-run live LLM first-pass lift percentages, and billed runtime token/cost savings across Cursor, Codex, Claude Code, and Antigravity.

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

**Historical comparison design** — the four arms were (A) original baseline, (B) baseline plus v2.9 Review Effectiveness, (C) baseline plus v2.9.1 Defect Prevention and (D) both changes together. These labels identify configurations, separate from the observation boundaries above. Compare matched inputs, starting SHAs, checks and budgets. Aspirational targets (`>=50%` fewer pre-review defects, `>=70%` fewer `HIGH`/`CRITICAL`, `>=85%` first acceptance, `>=70%` fewer req omissions, `>=60%` fewer edge-case misses, `>=40%` fewer review/fix tokens, `>=30%` fewer total tokens, `<5%` `XS`/`S` `LOW` overhead, `0 B` always-on growth) remain **evaluation goals** pending matched live runs.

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

**Optional across milestones.** Use a paired comparison when deciding between alternatives or substantiating an efficiency claim. No [roadmap milestone](roadmap.md) requires a benchmark. Continue to run mandatory regression, native adapter, static context and platform checks even when runtime usage is unavailable; optional live IDE workflow evidence is governed by the [release validation policy](roadmap.md#release-validation-policy).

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

### Matched task pilot

The [roadmap](roadmap.md#proposed-follow-up-milestones) separates two questions. For v2.9.9 compare B3 before and after **one optimization**. For v2.9.10 compare **the same host with and without B3**. Keep the two comparisons separate. These comparison protocols are optional; the [historical benchmark reports](../research/validation/v2-9-9-benchmark-summary.md) are descriptive and do not establish general improvement.

Start with six anonymized tasks per comparison, one attempt per arm per task (12 initial attempts). Include two small fixes, an asynchronous UI race, an API change affecting an unchanged consumer, a multi-module refactor and recovery after interruption. Use public substitutes where needed. Keep private source, transcripts and usage logs out of the repository.

1. Freeze the starting SHA, requirements, allowed paths, expected behavior and independent checks. Match the host, model, effort, tools and budget. Isolate workspaces, vary arm order and record the actual order. Reserve fresh cases for follow-up.
2. Save each candidate before review, after internal remediation and at independent acceptance. Record the outcome at each available stage. Count a corrective round when review leads to edits and another check. Track review-only reruns and reviewer calls separately.
3. Have an independent grader compare the same cases, including valid alternatives and previously working consumers. Claim blinding only when isolation is demonstrated. Track confirmed unique defects that escaped review, new regressions introduced by fixes and recurrences after a verified repair.
4. Report first-pass and final acceptances against all assigned tasks per arm. Show missing attempts, retries, interventions and matched ties. Include failed attempts in total cost. With zero verified completions the cost per result is undefined. Missing usage stays `UNKNOWN`.

Treat a small pilot as descriptive. If live attempts are unavailable, report only what deterministic replay exercised. The [v2.9.7 pilot](#v297-public-implementation-comparison) did not measure end-to-end review rounds.

### v2.9.10 canonical guidance revalidation (T016)

The Wave 6-12 canonical guidance, role fixtures and release pin evidence remains historical under Master Plan v9. Current revalidation covers the native eval contract suite and declared guidance dependencies; strict native context measurement observed 13,567 bytes and zero warnings, and the exact adapter materialization fixture selected one test and passed. These are static/native checks, not live host validation. F09 (ledger-required preflight routing) remains open for T022; no new Worktree Reuse acceptance is inferred.

### v2.9.10 integrated canonical guidance revalidation (Master Plan v11)

F08 now specifies proof-specific freshness, F09 requires preflight on every ledger-required route, and Worktree Lifecycle establishes explicit status/release/reuse for both workflows. Integrated scoped native fixture checks selected 38 eval-contract tests and passed all 38; strict context remained 13,567 bytes with zero warnings, and the current exact adapter materialization fixture passed 1/1. The v11 task receipt is obtained separately. Prior results remain historical; these checks do not establish full candidate, cumulative ledger, or live host acceptance.

### v2.9.10 current frontdoor revalidation (Master Plan v12)

T026 aligns four existing Ship/Research-Ship command and adapter entrypoints with lifecycle status before mutation, PREPARED blocking, read-only status without a work item, and verified explicit adoption. The isolated exact contract rejected five deliberate omissions (one for each frontdoor and the native command table); restoring all content passed, with command/adapter parity retained. The native reference documents status/release/reuse/recover with expected identity and explicit reason or slug as applicable. The integrated static suite passed 38/38 and the existing 14 commands and strict context caps remain unchanged. These recorded controls are static/native evidence, not a live IDE or final-candidate acceptance; the v12 task receipt is generated separately.

### v2.9.10 cumulative guidance delta (Master Plan v12)

Independent actual-delta review accepted the bounded U15 final gate correction: a successful verify-run can omit verify-check only with the applicable input-identity proof, not merely no edits; required full scope and ledger acceptance are preserved. U11 documentation now explicitly requires a clean live worktree for lifecycle release/reuse/recover, and U16 Unreleased records the scoped change without a release claim. These are canonical corrections; T016 native static revalidation is recorded independently, not evidence of the final committed T018 gate. Earlier abandoned T018 verification claims and historical receipts remain unaltered.
