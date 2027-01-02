# Evaluation fixtures

Philosophy: [`docs/evaluation.md`](../docs/evaluation.md).

**Status:** `476` YAML activation, boundary, rule, review-loop, command, and workflow fixtures across 6 top-level categories. Automated LLM runner and CI **deferred** (decision-005).

```bash
cargo test --test eval_contracts
```

Static contract assertions and YAML schema checks only — live behavioral AI evaluation remains **`NOT_VERIFIED`** and automated LLM scoring is deferred (decision-005).

| Area | Cases | Notes |
| --- | ---: | --- |
| `skills/` | 222 | `2/2/2` minimum across all `25` canonical skills (`should-trigger`, `should-not-trigger`, `near-miss`), including `6` fixtures each in `specification-engineering/`, `database-engineering/`, `observability-reliability/`, `concurrency-safety/`, `performance-engineering/`, `pr-feedback/`, `7` in `testing-strategy/` (incl. lean regression fixture reuse), `8` in `context-engineering/` and `api-design/`, `9` in `simplest-correct/`, `10` in `problem-solving/`, `accessibility/`, and `typescript-contracts/`, `12` in `react-performance/`, `13` in `nodejs-runtime/`, `14` in `dotnet-backend/` (consolidated ASP.NET + C# async), `15` in `react-components/` (components + hooks/effects/forms) and `code-review/`, and `16` in `threejs/` (Three.js + R3F ownership/delta) |
| `rules/` | 10 | Comply/violate samples across `comply/` (`3`), `violate/` (`3`), `engineering-principles/` (`2`), and `portability/` (`2`) |
| `agents/` | 18 | `b3-planner` (`6`, `3` should-trigger / `2` should-not-trigger / `1` near-miss), `b3-architecture-reviewer` (`4`, incl. `design-only` & security intentional complexity), `b3-performance-reviewer` (`5`, incl. speculative hot-path cache), and `b3-security-reviewer` (`3`, trigger/not-trigger/near-miss) |
| `review-loop/` | 42 | Spec + orchestration scenarios across all `8` subfolders (`adaptive-sizing/`, `orchestration/`, `quality-gate/`, `false-positive/`, `false-convergence/`, `tool-failure/`, `iteration-limit/`, `finding-lifecycle/`, incl. v2.9.3 PR B.1 anti-layering, LOC-only block, and simplification-safety fixtures; see [`review-loop/README.md`](review-loop/README.md) and `cargo test --test eval_contracts`) |
| `commands/` | 30 | Standalone, daily engineering (`research`, `audit`, `refactor`), PR-feedback, and canonical orchestration command boundaries, verify provenance, and loop convergence (`evals/commands/` + `cargo test --test eval_contracts`) |
| `workflows/clarification/` | 17 | Requirement clarification gate heuristic threshold (`96%`), non-blocking material-ambiguity trigger, field-level config precedence, `A..F` partial-ambiguity isolation, Parent-only worker consolidation, targeted reassessment, and disabled-mode safety invariants (behavioral compliance **NOT VERIFIED**) |
| `workflows/orchestration/` | 23 | Semantic orchestration scenarios for adaptive scheduling, event-driven `A..E` continuous release, active-worker write/RW/slot admission, incremental isolated-WT integration (`--worker-bases`), mid-wave resume, 4 isolation modes, single-writer PR/evidence governance, `DISPUTED`/failure isolation, staleness rejection, reviewer independence, and `--inherit` forced inheritance |
| `workflows/hooks/` | 8 | Native Guard & event-driven hook scenarios (Tier 0 containment, Tier 1 precommit reuse, `off` workflow fallback, `audit` mode, host protocol honesty, opt-in install/user-hook preservation, recursion/parallelism, 96% clarification boundary) |
| `workflows/static-analysis/` | 8 | Adaptive static analysis & offloading scenarios (Parent-once 5-priority untrusted-safe discovery + `REUSE`, `FALLBACK` vs explicit `BOOTSTRAP`, `L1`-`L4` dead code + production-consumer verification, unused deps/duplicates/complexity, security/boundary offloading, scoped safe auto-fix + `VERIFY_STALE`, baseline regression attribution, and `WORKFLOW_ONLY` hook/guard boundary) |
| `workflows/context-intelligence/` | 8 | v2.4 Adaptive Execution & Context Intelligence corpus (XS single-file fix, S local refactor, M multi-file feature, L cross-module change, monorepo hierarchical context navigation, general chat without `/b3-*`, context resume/compaction, and concurrent subagent execution) |
| `workflows/ship/` | 76 | Lifecycle scenarios for `/b3-ship` (4-mode wave partitioning, ownership provenance, JIT freshness, context routing, verify receipts, synthesis scenarios `01`–`08`, pre-code complexity trigger, routine `XS` zero-overhead, v2.9 final review, v2.9.1 defect prevention, v2.9.2 Build method / required-case proof / narrow-rerun controls, and v2.9.3 PR B.1 minimal-sufficient-change fixtures). Live `/b3-ship` agent compliance **NOT VERIFIED** |
| `workflows/research-ship/` | 14 | Research-first delivery scenarios for `/b3-research-ship` (evidence freshness, contradictory sources, domain-unit isolation, governance/editorial gates, provider-neutral `merge-policy-check`, and resume). Live host/PR compliance **NOT VERIFIED** |

See [`../skills/README.md`](../skills/README.md).
