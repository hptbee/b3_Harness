# Evaluation fixtures

Philosophy: [`docs/evaluation.md`](../docs/evaluation.md).

**Status:** `407` YAML activation, boundary, rule, review-loop, command, and workflow fixtures across 6 top-level categories. Automated LLM runner and CI **deferred** (decision-005).

```bash
cargo test --test eval_contracts
```

Static contract assertions and YAML schema checks only — live behavioral AI evaluation remains **`NOT_VERIFIED`** and automated LLM scoring is deferred (decision-005).

| Area | Cases | Notes |
| --- | ---: | --- |
| `skills/` | 204 | `2/2/2` minimum across all `29` canonical skills (`should-trigger`, `should-not-trigger`, `near-miss`), including `6` fixtures each in `specification-engineering/`, `database-engineering/`, `observability-reliability/`, `concurrency-safety/`, `performance-engineering/`, `pr-feedback/`, `8` in `context-engineering/`, `9` in `simplest-correct/`, and `14` in `code-review/` |
| `rules/` | 10 | Comply/violate samples across `comply/` (`3`), `violate/` (`3`), `engineering-principles/` (`2`), and `portability/` (`2`) |
| `agents/` | 7 | `b3-architecture-reviewer` (`3`, incl. `design-only`) and `b3-performance-reviewer` (`4`); security still thin |
| `review-loop/` | 32 | Spec + orchestration scenarios across all `8` subfolders (`adaptive-sizing/`, `orchestration/`, `quality-gate/`, `false-positive/`, `false-convergence/`, `tool-failure/`, `iteration-limit/`, `finding-lifecycle/`; see [`review-loop/README.md`](review-loop/README.md) and `cargo test --test eval_contracts`) |
| `commands/` | 27 | Standalone, daily engineering (`research`, `audit`, `refactor`), PR-feedback, and canonical orchestration command boundaries, verify provenance, and loop convergence (`evals/commands/` + `cargo test --test eval_contracts`) |
| `workflows/clarification/` | 17 | Requirement clarification gate heuristic threshold (`96%`), non-blocking material-ambiguity trigger, field-level config precedence, `A..F` partial-ambiguity isolation, Parent-only worker consolidation, targeted reassessment, and disabled-mode safety invariants (behavioral compliance **NOT VERIFIED**) |
| `workflows/orchestration/` | 22 | Semantic orchestration scenarios for adaptive scheduling, event-driven `A..E` continuous release, active-worker write/RW/slot admission, incremental isolated-WT integration (`--worker-bases`), mid-wave resume, 4 isolation modes, single-writer PR/evidence governance, `DISPUTED`/failure isolation, staleness rejection, and reviewer independence |
| `workflows/hooks/` | 8 | Native Guard & event-driven hook scenarios (Tier 0 containment, Tier 1 precommit reuse, `off` workflow fallback, `audit` mode, host protocol honesty, opt-in install/user-hook preservation, recursion/parallelism, 96% clarification boundary) |
| `workflows/static-analysis/` | 8 | Adaptive static analysis & offloading scenarios (Parent-once 5-priority untrusted-safe discovery + `REUSE`, `FALLBACK` vs explicit `BOOTSTRAP`, `L1`-`L4` dead code + production-consumer verification, unused deps/duplicates/complexity, security/boundary offloading, scoped safe auto-fix + `VERIFY_STALE`, baseline regression attribution, and `WORKFLOW_ONLY` hook/guard boundary) |
| `workflows/ship/` | 58 | Lifecycle scenarios for `/b3-ship` (4-mode wave partitioning, ownership provenance, JIT freshness, context routing, verify receipts, synthesis scenarios `01`–`08`). Live `/b3-ship` agent compliance **NOT VERIFIED** |
| `workflows/research-ship/` | 14 | Research-first delivery scenarios for `/b3-research-ship` (evidence freshness, contradictory sources, domain-unit isolation, governance/editorial gates, provider-neutral `merge-policy-check`, and resume). Live host/PR compliance **NOT VERIFIED** |

See [`../skills/README.md`](../skills/README.md).
