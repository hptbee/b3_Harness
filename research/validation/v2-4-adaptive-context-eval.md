# v2.4 Adaptive Execution & Context Intelligence — Verification & Before/After Evidence

- **Date:** 2026-12-15
- **Baseline revision:** `bb35e62f40b37c7cbac9b4662be0f2af9bdecdd9` (`v2.3.1`, `origin/main`)
- **Optimized branch:** `feat/v2.4-adaptive-context` (isolated clone `D:/Project/b3_Harness_v24`, isolated B3 state `b3-harness-v24-*`)
- **Decision provenance:** [`../decisions/decision-021-v2-4-runtime-portability-defer.md`](../decisions/decision-021-v2-4-runtime-portability-defer.md), [`../decisions/decision-022-v2-4-adaptive-context-intelligence.md`](../decisions/decision-022-v2-4-adaptive-context-intelligence.md)

> **Honesty boundary:** Static file-byte budgets and deterministic CLI/test outcomes below were **directly executed** in this workspace. Paired live IDE sessions across Cursor, Codex, Claude Code, and Antigravity (including live billed tokens, wall-clock LLM latency, and live IDE hook execution) were **not** executed in this session and remain explicitly **`UNKNOWN`** / **`NOT_VERIFIED`**. Static file bytes are never equated to billed runtime tokens.

## 1. Before / After Comparison (`bb35e62` v2.3.1 vs `feat/v2.4-adaptive-context`)

| Metric / Capability | v2.3.1 Baseline (`bb35e62`) | v2.4 (`feat/v2.4-adaptive-context`) | Verification Status |
| --- | --- | --- | --- |
| `always_on_total` (`b3 context measure --strict`) | `13765 B` (`AGENTS.md=2555 B`, `rules=5236 B`, `39` frontmatters=`5974 B`, `0` warnings) | `13765 B` (`+0 B`, `0` warnings) | `CLI_VERIFIED` |
| `workflows/references/context-routing.md` | `2846 B` | `2914 B` (`+68 B` within `3000 B` cap, adds 5-tier live-first ladder, hierarchical context, skill routing, noise, Research Ship boundary & 7-field exploration) | `CLI_VERIFIED` |
| `workflows/references/static-analysis.md` | `6497 B` | `6494 B` (`-3 B`, adds `recommended_verify_scope` + `--reuse-from auto`) | `CLI_VERIFIED` |
| `workflows/ship.md` / `review-loop/strategy.md` | `9466 B` / `5165 B` | `9496 B` / `5176 B` (within `9500 B` / `5200 B` caps, `0` warnings) | `CLI_VERIFIED` |
| External Cargo dependencies / new Rust modules | `0` crates | `0` crates / `0` new Rust modules (extended existing canonical owners only) | `CLI_VERIFIED` |
| Hierarchical directory-local context discovery (`0` Git calls) | Absent (`0` subdirectory instruction resolution in CLI or packets) | `b3 context resolve` + `local_instructions` in `run-check --packet` & `--resume-packet` (ancestor->descendant, writable vs read-only, host-root deduped, symlink/escape fail-closed, trailing-slash & `[id]` route safe) | `CLI_VERIFIED` |
| Advisory path-derived skill hints fallback | Absent | Deterministic `suggested_skills` in `b3 context resolve` + optional trimmable task-packet field (zero skill engine / zero unrelated domain loads) | `CLI_VERIFIED` |
| Context noise exclusions (`src/fs.rs`) | 7 lockfiles + 6 suffixes; no dir predicate | Shared `is_discovery_noise_dir` + depth-scoped `is_noise_dir_at` (root `target`/`coverage` only; nested `src/target/*` & `src/coverage/*` preserved) + 11 lockfiles + 13 suffixes; secrets & tracked contracts preserved | `CLI_VERIFIED` |
| Verification scope recommendation (`diff-scope`) | Absent | Deterministic `recommended_verify_scope` + `verify_scope_reason` (`CRITICAL`, manifests/lockfiles incl. `bun.lockb`, shared contracts, `>=L`, `>=3` language-agnostic modules -> `full`; localized -> `scoped`) | `CLI_VERIFIED` |
| Verification receipt reuse (`verify-run --reuse-from`) | Explicit CSV only; per-candidate tree-map recompute | Cached single `TreeFingerprintMaps` across candidates + safe `--reuse-from auto` scanning non-link `*.verify` in run `evidence/` (fail-closed on stale/mismatch/scope-upgrade/corrupt) | `CLI_VERIFIED` |
| Eval fixtures (`evals/`) | `404` YAML fixtures | `412` YAML fixtures (`+8` v2.4 corpus fixtures under `evals/workflows/context-intelligence/`) | `FIXTURE_VERIFIED` |
| Runtime input/output/cache tokens | `UNKNOWN` | `UNKNOWN` | `NOT_VERIFIED` |
| Total billed cost | `UNKNOWN` | `UNKNOWN` | `NOT_VERIFIED` |
| Live LLM wall-clock duration / tool calls / retries | `UNKNOWN` | `UNKNOWN` | `NOT_VERIFIED` |
| Live paired Cursor/Codex/Claude/Antigravity runs | `NOT_VERIFIED` | `NOT_VERIFIED` (Cursor primary live target pending post-integration paired runs) | `NOT_VERIFIED` |

## 2. Representative 8-Scenario Evaluation Corpus (`evals/workflows/context-intelligence/`)

| # | Scenario | Fixture | Deterministic Backing | Live Host Status |
| --- | --- | --- | --- | --- |
| 1 | XS: single-file fix | `01-xs-single-file-fix.yaml` | `diff-scope` (`scoped`/`localized_scope`), Live-First tier 1 | `FIXTURE_VERIFIED` / `CLI_VERIFIED` (live `NOT_VERIFIED`) |
| 2 | S: local refactor | `02-s-local-refactor.yaml` | `symbol-check`, `verify-run --reuse-from auto` | `FIXTURE_VERIFIED` / `CLI_VERIFIED` (live `NOT_VERIFIED`) |
| 3 | M: multi-file feature | `03-m-multi-file-feature.yaml` | `diff-scope` (`full`/`shared_contract_change`), `b3 context resolve` | `FIXTURE_VERIFIED` / `CLI_VERIFIED` (live `NOT_VERIFIED`) |
| 4 | L: cross-module change | `04-l-cross-module-change.yaml` | `diff-scope` (`full`/`multi_module_code_change`), 7-field exploration contract | `FIXTURE_VERIFIED` / `CLI_VERIFIED` (live `NOT_VERIFIED`) |
| 5 | Monorepo hierarchical context navigation | `05-monorepo-hierarchical-context.yaml` | `b3 context resolve` unit & integration suites (`core_context_resolve_zero_git_and_noise_boundaries`) | `FIXTURE_VERIFIED` / `CLI_VERIFIED` (live `NOT_VERIFIED`) |
| 6 | General chat without explicit B3 commands | `06-general-chat-no-command.yaml` | 0-Git `b3 context resolve` (bracketed `[id]` routes, non-escalation) | `FIXTURE_VERIFIED` / `CLI_VERIFIED` (live `NOT_VERIFIED`) |
| 7 | Context resume and compaction | `07-context-resume-and-compaction.yaml` | `s34_hierarchical_local_instructions_in_task_and_resume_packets` | `FIXTURE_VERIFIED` / `CLI_VERIFIED` (live `NOT_VERIFIED`) |
| 8 | Concurrent subagent execution | `08-concurrent-subagent-execution.yaml` | `s27` + `s34` + `s31`/`s32`/`s33` (`run_intelligence`) | `FIXTURE_VERIFIED` / `CLI_VERIFIED` (live `NOT_VERIFIED`) |

## 3. Cross-Host Compatibility Classification

| Host | Adapter Sync / Install (`b3 sync`/`install`) | Native `b3 context resolve` / `guard` CLI | Hierarchical Context & Skill Routing Fallback | Compaction Hook (`BeforeCompact`) | Live IDE Runtime & Telemetry |
| --- | --- | --- | --- | --- | --- |
| **Cursor** (primary live target) | `CLI_VERIFIED` (`adapters_and_hosts`) | `CLI_VERIFIED` | `CLI_VERIFIED` / `FIXTURE_VERIFIED` (native rules + `b3 context resolve`) | `UNSUPPORTED_BY_HOST` | `NOT_VERIFIED` |
| **Codex** | `CLI_VERIFIED` (`adapters_and_hosts`) | `CLI_VERIFIED` | `CLI_VERIFIED` / `FIXTURE_VERIFIED` (`.agents/skills/` + `b3 context resolve` fallback) | `UNSUPPORTED_BY_HOST` | `NOT_VERIFIED` |
| **Claude Code** | `CLI_VERIFIED` (`adapters_and_hosts`) | `CLI_VERIFIED` | `CLI_VERIFIED` / `FIXTURE_VERIFIED` (`CLAUDE.md` native + `b3 context resolve`) | `CLI_VERIFIED` (`PreCompact` advisory fixture; live `NOT_VERIFIED`) | `NOT_VERIFIED` |
| **Antigravity** | `CLI_VERIFIED` (`adapters_and_hosts`) | `CLI_VERIFIED` | `CLI_VERIFIED` / `FIXTURE_VERIFIED` (plugin + `b3 context resolve` fallback) | `UNSUPPORTED_BY_HOST` | `NOT_VERIFIED` (prior v2.2/v2.3 `/b3-ship` trace in `antigravity-host-v1.md`) |

## 4. Remaining Risks, Uncertainties & Integration Dependency

- **Concurrent v2.3.1 integration gate:** Peer work (`feat/pr-comment-and-inherit` in `D:/Project/b3_Harness`) has not yet merged to `origin/main`. Final v2.4 integration must rebase onto post-merge `origin/main`, reconcile any additive overlap in `src/cli.rs`, `src/lib.rs`, `src/guard/packets.rs`, `evals/README.md`, and `tests/eval_contracts.rs`, and re-run full regression suites before merging or tagging.
- **Live runtime metrics:** Paired Cursor baseline-vs-v2.4 live runs (capturing actual input/output/cache tokens, billed cost, latency, and human interventions) remain unexecuted and must be run after integration before claiming runtime token reductions.
