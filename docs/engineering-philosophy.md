# Engineering Philosophy

The governing principle of B3 Harness is:

> Maximum Engineering Quality × Maximum Safe Parallelism × Minimum Necessary Context × Minimum Total Cost per Verified Result

> Simple by design, safe by default, fast enough, optimized by evidence.

Every workflow, skill, subagent dispatch, and optimization is evaluated against verified engineering outcomes per unit of total cost and context—never raw speed, raw agent count, or unverified output. B3 may accept reasonable performance trade-offs to achieve better correctness, safety, verified quality, simplicity, maintainability, context efficiency, or lower total execution cost; however, performance must remain practical, responsive, and proportionate to the value delivered.

**Product north star:** Make the coding agents developers already use complete real tasks with less total token/context spend, fewer retries, and less manual correction. Current daily usage spans Cursor, Codex, and Antigravity, with host-neutral adapters including Claude Code; the architecture stays portable for additional coding-agent CLIs. Native Rust checks provide deterministic execution but do not constitute a standalone AI model/agent runtime. See the [canonical roadmap](roadmap.md).

## Precedence

This philosophy operates strictly inside the authority stack in [`precedence.md`](precedence.md) (ranks 1–8 remain unchanged and authoritative):

1. Safety / platform constraints
2. Explicit user request
3. Project / repository requirements
4. Hard rules
5. Strong engineering guidelines
6. Technology-specific guidance
7. Personal preferences
8. Optional suggestions

Lower-ranked optimizations or preferences never override higher-ranked constraints.

## Core Invariants

1. Safety and correctness are non-negotiable.
2. Verification must be evidence-based.
3. Independent review must remain independent.
4. Fail-closed behavior must be preserved.
5. Project requirements and governance take precedence.
6. Agents receive only the minimum necessary context.
7. Optimize total cost, including retries, orchestration, verification, review, and integration.
8. Parallel execution is an optimization, not a quality requirement.
9. Host-neutral architecture must be preserved.
10. Prefer the simplest correct solution over unnecessary abstractions.

## Performance Proportionality

Governing principles for balancing quality, simplicity, total cost, and runtime responsiveness (subject to [`precedence.md`](precedence.md)):

### 1. Performance Proportionality
- Performance is an essential engineering constraint, not the ultimate objective.
- Reasonable performance trade-offs are acceptable when they deliver demonstrable engineering value.
- Never sacrifice essential correctness, security, verification integrity, or independent review solely for speed.
- Never use safety or correctness to justify unnecessary complexity or excessive latency.
- Significant performance regressions require measurement and explicit justification.
- Frequent execution paths must remain lightweight and responsive.
- Expensive operations must be conditional, risk-driven, and proportionate to the task.

### 2. Simplicity First
- Prefer the simplest correct solution with acceptable performance.
- Remove unnecessary components rather than optimize unnecessary components.
- Eliminate redundant guards, computation, configuration, abstractions, orchestration, context loading, and compatibility layers when their removal preserves required contracts.
- Do not introduce permanent infrastructure for hypothetical future requirements.
- Every additional layer must justify its implementation, maintenance, context, and runtime costs.

### 3. Total Cost Optimization
Evaluate optimizations against the complete lifecycle:
- Engineering quality and verified completion.
- Total token and context consumption.
- Execution latency and throughput.
- Agent dispatch and coordination overhead.
- Verification and review costs.
- Retries and human intervention.
- Implementation and maintenance complexity.

A locally faster operation is not necessarily a better solution if it increases total cost or reduces verified quality.

### 4. Evidence-Based Performance
- Measure relevant performance before claiming improvements.
- Evaluate hot paths separately from infrequent operations.
- Preserve existing validated performance budgets.
- Do not invent universal latency thresholds or arbitrary percentage targets.
- Use representative workloads and comparable environments.
- Report unavailable measurements as `UNKNOWN`.
- Reject unnecessary or disproportionate performance degradation.

### 5. Decision Rule
When evaluating an existing or proposed component:
- `KEEP` when it protects a necessary invariant or delivers demonstrated value.
- `SIMPLIFY` when equivalent outcomes can be achieved with less complexity.
- `MERGE` when responsibilities genuinely overlap.
- `MAKE CONDITIONAL` when the cost is justified only for particular risks or workloads.
- `REMOVE` when the component is redundant, unused, speculative, or costs more than the value it delivers.

## Execution Principle

> Maximum safe parallelism, not maximum agent count: run inline when simple, parallel continuously across verified independent work, and sequential when dependencies, shared state, insufficient isolation, or overhead outweigh concurrency.

In practice:

- **Context minimization:** Load only the smallest relevant skill, diff/delta, or `<=25L` context packet rather than full-repo dumps.
- **Total-cost awareness:** Account for orchestrator coordination, wave checks, retries, verification, independent review, and merge/integration—not just worker build time. Never spawn extra workers unless net throughput or quality justifies the overhead.
- **Continuous dependency-aware dispatch:** Model multi-unit work as a minimal dependency graph; dispatch ready independent units right away and release newly unblocked dependents immediately once prerequisites verify, retaining barriers only for shared integration or commits. On partial ambiguity ([`../workflows/references/clarification-gate.md`](../workflows/references/clarification-gate.md)), Parent isolates only affected workstreams (holding blocked tasks and their dependents) while continuing safe independent discovery or unblocked units without speculative edits; the `96%` threshold is a proportional heuristic that never blocks on score alone when zero actionable material ambiguity remains.
- **Adaptive concurrency:** Scale active workers dynamically by available independent work, context budget, host limits, CPU/memory/rate limits, and cost/throughput benefit rather than fixed `3`/`4` worker caps.
- **4 isolation modes (least-expensive-safe):** Select the lightest safe mode (`SHARED_READ_ONLY` for read-only analysis/review without worktrees, `SHARED_DISJOINT_WRITES` in one worktree only when strictly disjoint and parent-validated, `ISOLATED_WRITES` via verified worktrees when independent incremental commits materially improve throughput or risk/side effects require it, or `SEQUENTIAL` fallback) — never create unnecessary worktrees or claim stronger isolation than the host enforces.
- **Incremental, verified commits (universal across all workflows and standalone work without B3 commands):** Split large changes into logical, independently verifiable commit units; commit each verified, risk-reviewed unit at the earliest safe opportunity under single-writer ownership while preserving verification, receipt freshness, and ownership invariants. Never wait for unrelated tasks or overall workflow completion, never commit in a shared worktree while peer writers remain active, batch verification where safe without unnecessarily delaying commits, use cumulative final review only for cross-cutting issues without repeating review of unchanged verified work, and never impose arbitrary commit quotas, forced fragmentation, unnecessary worktrees, or automatic push/merge.
- **Native-first `b3` CLI & canonical ownership:** Execute deterministic 0-token checks via native `b3` (`b3 guard`, `b3 hook`, `b3 pr`, `b3 sync`, `b3 install`, `b3 config`, `b3 context measure`, `b3 context resolve`) and enforce single-source ownership: workers execute bounded units without nested spawning, while the parent orchestrator owns shared state, integration, commits, and external PR mutations.
- **Deterministic tool offloading:** Never spend AI tokens on checks deterministic tools perform reliably — discover and run project-native linters, typecheckers, SAST, dead-code/unused-symbol checks, and scoped safe auto-fixes before verification and AI review using `REUSE` → `FALLBACK` → authorized `BOOTSTRAP` progression ([`../workflows/references/static-analysis.md`](../workflows/references/static-analysis.md)).

## Outcome Before Infrastructure

- **Baseline before claiming savings:** Compare the same host/model/task with and without B3. Measure total tokens, verified completion, wall-clock time, retries, and human interventions. Use `UNKNOWN` for unavailable runtime telemetry; static prompt-byte estimates are not actual bills.
- **Minimize coordination tax:** Extra agents, reviews, context refreshes, and guards must justify their overhead. Inline/no-dispatch is the default when it is the simplest safe option; high-risk independent review still applies when warranted.
- **No speculative runtime rebuild:** Integrate an existing coding-agent host through a minimal capability boundary when a real need arises. Private/custom adapters stay outside the public core.
- **Evidence-gated expansion:** A new layer must pass reproducible end-to-end evaluation and fit one canonical owner before it becomes a permanent part of B3.

## Operational Cross-Links

- **Full delivery lifecycle:** [`../workflows/ship.md`](../workflows/ship.md) (wave isolation, `Context Packet`, verification receipts, sequential commit integration).
- **Research-first delivery:** [`../workflows/research-ship.md`](../workflows/research-ship.md) (unit isolation, provenance gates, single-writer serialization).
- **Subagent dispatch & optional model selection:** [`../workflows/references/dispatch-naming.md`](../workflows/references/dispatch-naming.md).
- **Typed configuration & governance policy:** [`configuration.md`](configuration.md) (5-layer `config.toml` precedence, adaptive model routing, trunk-only `.b3/policy.toml`).
- **Proportional clarification gate (`96%` heuristic default):** [`../workflows/references/clarification-gate.md`](../workflows/references/clarification-gate.md).
- **Adaptive static analysis & mechanical offloading:** [`../workflows/references/static-analysis.md`](../workflows/references/static-analysis.md).
- **Proposed measurement methodology:** [`evaluation.md`](evaluation.md).
