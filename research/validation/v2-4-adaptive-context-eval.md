# v2.4 Adaptive Execution & Context Intelligence — Verification & Before/After Evidence

- **Date:** 2026-12-15
- **Baseline revision:** `1a042d67d6a27cd40090c7a9cbf023f72ce6c30a` (`v2.3.2`, post-PR-#85 reconciled `origin/main`; originally branched from `bb35e62` `v2.3.1`)
- **Optimized branch:** `feat/v2.4-adaptive-context` (isolated clone `D:/Project/b3_Harness_v24`, isolated B3 state `b3-harness-v24-*`, draft PR #86)
- **Primary validation host:** **Antigravity** (live CLI + `SHARED_READ_ONLY` independent reviewer subagent validation executed in-session against local `target/debug/b3.exe`)
- **Decision provenance:** [`../decisions/decision-021-v2-4-runtime-portability-defer.md`](../decisions/decision-021-v2-4-runtime-portability-defer.md), [`../decisions/decision-022-v2-4-adaptive-context-intelligence.md`](../decisions/decision-022-v2-4-adaptive-context-intelligence.md)

> **Honesty boundary:** Static file-byte budgets, deterministic CLI/integration suites, and the live **Antigravity** runtime smoke checks below were **directly executed** in this workspace against locally built `target/debug/b3.exe`. Live runtime input/output/cache token telemetry, billed cost, live LLM wall-clock comparisons, live IDE hook interception (`BeforeCompact` is `UNSUPPORTED_BY_HOST` on Antigravity/Cursor/Codex), and live interactive sessions in **Cursor**, **Codex**, and **Claude Code** remain explicitly **`UNKNOWN`** / **`NOT_VERIFIED`**. Static file bytes are never equated to billed runtime tokens.

## 1. Before / After Comparison (`1a042d6` v2.3.2 vs `feat/v2.4-adaptive-context`)

| Metric / Capability | v2.3.2 Baseline (`1a042d6`) | v2.4 (`feat/v2.4-adaptive-context`) | Verification Status |
| --- | --- | --- | --- |
| `always_on_total` (`b3 context measure --strict`) | `13779 B` (`AGENTS.md=2555 B`, `rules=5236 B`, `39` frontmatters=`5988 B`, `0` warnings) | `13779 B` (`+0 B`, `0` warnings) | `LIVE_RUNTIME_VERIFIED` (Antigravity) / `CLI_VERIFIED` |
| `workflows/references/context-routing.md` | `2846 B` | `<= 3000 B` cap (`0` warnings; adds 5-tier live-first ladder, nested 0-Git hierarchical context + `--host` precedence, skill routing, discovery-vs-diff noise separation, Research Ship boundary & 7-field exploration) | `CLI_VERIFIED` |
| `workflows/references/static-analysis.md` | `6497 B` | `6494 B` (`-3 B`, adds `recommended_verify_scope` + `--reuse-from auto`) | `CLI_VERIFIED` |
| `workflows/ship.md` / `review-loop/strategy.md` | `9466 B` / `5165 B` | `9496 B` / `5176 B` (within `9500 B` / `5200 B` caps, `0` warnings) | `CLI_VERIFIED` |
| External Cargo dependencies / new Rust modules | `0` crates | `0` crates / `0` new Rust modules (extended existing canonical owners only) | `CLI_VERIFIED` |
| Hierarchical directory-local context (`0` Git calls, nested roots, fail-closed, host precedence) | Absent (`0` subdirectory instruction resolution in CLI or packets) | `b3 context resolve [--host auto\|cursor\|codex\|claude\|antigravity]` + unified fail-closed `local_instructions` across `run-check --packet` & `--resume-packet` (reuses pure-FS `.git` root discovery from nested subdirs, respects isolated `worker_root` + immutable dispatch `write_paths`/`read_paths` + `consumed_outputs` + `read_only_deps`, applies `AGENTS.override.md > AGENTS.md` + thin `@AGENTS.md` bridge dedup, fails closed on rejected paths and symlink/non-regular/I/O instruction errors) | `LIVE_RUNTIME_VERIFIED` (Antigravity) / `CLI_VERIFIED` |
| Advisory path-derived skill hints fallback | Absent | Deterministic `suggested_skills` in `b3 context resolve` + optional trimmable task-packet field (zero skill engine / zero unrelated domain loads) | `CLI_VERIFIED` |
| Discovery noise vs diff/review integrity (`src/fs.rs`, `src/guard/scope.rs`) | 7 lockfiles + 6 suffixes; no dir predicate | Strict separation: `is_discovery_noise_dir` / `is_noise_dir_at` (discovery-only) vs `test_noise_file` (diff artifact suffixes/lockfiles only). Tracked source files under `target/`/`node_modules/`/`coverage/` stay in `review_files` and content risk scanning; `eval_risk_for_subset` scans `review_files + noise_files` so `CRITICAL` and mandatory specialists are never masked | `LIVE_RUNTIME_VERIFIED` (Antigravity) / `CLI_VERIFIED` |
| Verification scope recommendation (`diff-scope`) | Absent | Deterministic `recommended_verify_scope` + `verify_scope_reason` (`CRITICAL`, manifests/lockfiles incl. `bun.lockb`, shared contracts, `>=L`, `>=3` language-agnostic modules -> `full`; localized -> `scoped`) | `LIVE_RUNTIME_VERIFIED` (Antigravity) / `CLI_VERIFIED` |
| Verification receipt reuse (`verify-run --reuse-from`) | Explicit CSV only; per-candidate tree-map recompute | Cheap pure-FS metadata prefilter (`prefilter_reuse_candidate`: `b3-verify-v1`, `PASS`, `exit_code=0`, `command_sha256`, `env_hash`, scope, `relevant_paths` coverage) **before** any Git fingerprint collection, union-scoped `shared_maps`, and safe `--reuse-from auto` scanning non-link `*.verify` in run `evidence/` (fail-closed on stale/mismatch/scope-upgrade/corrupt) | `LIVE_RUNTIME_VERIFIED` (Antigravity) / `CLI_VERIFIED` |
| Eval fixtures (`evals/`) | `406` YAML fixtures | `414` YAML fixtures (`+8` v2.4 corpus fixtures under `evals/workflows/context-intelligence/`) | `FIXTURE_VERIFIED` |
| Runtime input/output/cache tokens | `UNKNOWN` | `UNKNOWN` | `NOT_VERIFIED` |
| Total billed cost | `UNKNOWN` | `UNKNOWN` | `NOT_VERIFIED` |
| Live LLM wall-clock duration / tool calls / retries | `UNKNOWN` | `UNKNOWN` | `NOT_VERIFIED` |

## 2. Live Antigravity Runtime Smoke Evidence (`LIVE_RUNTIME_VERIFIED`)

Executed live inside Antigravity on Windows against locally built `D:/Project/b3_Harness_v24/target/debug/b3.exe` (global `b3` binary, host adapters, and peer PR #85 workspace untouched):

| # | Smoke Check | Executed Command / Flow | Observed Result | Status |
| --- | --- | --- | --- | --- |
| S1 | Always-on static context gate | `b3 context measure --repo-root . --strict` | `always_on_total: 13779 B` (`+0 B` vs `v2.3.2`), `warnings: 0`, exit `0` | `LIVE_RUNTIME_VERIFIED` |
| S2 | Root context resolution (`--host antigravity`) | `b3 context resolve --paths src/context.rs,src/guard/packets.rs --host antigravity --format json` | `status=CONTEXT_OK`, `host=antigravity`, `root_instructions=["AGENTS.md"]` (`CLAUDE.md` bridge deduped), exit `0` | `LIVE_RUNTIME_VERIFIED` |
| S3 | Nested directory pure-FS root discovery | `cd src/guard && b3 context resolve --paths packets.rs --host antigravity` | Discovered enclosing repo root with `0` Git calls: `CONTEXT_OK: root_instructions=AGENTS.md`, exit `0` | `LIVE_RUNTIME_VERIFIED` |
| S4 | Adaptive diff scope & risk scanning | `b3 guard diff-scope --repo-root . --base-sha bb35e62` | `risk_level=CRITICAL`, `risk_signals=fs_git_security`, `recommended_specialists=b3-security-reviewer`, `recommended_verify_scope=full`, `verify_scope_reason=critical_risk`, exit `0` | `LIVE_RUNTIME_VERIFIED` |
| S5 | `verify-run --reuse-from auto` HIT & scope-upgrade MISS | Seed `SMOKE1` (`--scope scoped`), re-run `SMOKE2` (`--scope scoped --reuse-from auto`), then `SMOKE3` (`--scope full --reuse-from auto`) | `SMOKE1`: `VERIFY_PASS` (`214 ms`); `SMOKE2`: `VERIFY_REUSED` from `SMOKE1.verify`; `SMOKE3`: fail-closed fresh `VERIFY_PASS` (`199 ms`, did not reuse scoped receipt) | `LIVE_RUNTIME_VERIFIED` |
| S6 | Live run resume packet | `b3 guard run-check --namespace ship --run-id 20261215-0939-v2-4-adaptive-context --resume-packet` | Rendered live run state, `progress_blockers` (PR #85 gate), `local_instructions`, and `packet_budget` (`telemetry:UNKNOWN`), exit `2` (`RESUME_ATTENTION`) | `LIVE_RUNTIME_VERIFIED` |
| S7 | Antigravity adapter dry-run, hook status & subagent dispatch | `b3 sync --host antigravity --dry-run`; `b3 hook status`; concurrent `SHARED_READ_ONLY` `b3-reviewer` / `b3-security-reviewer` / `b3-architecture-reviewer` subagents | `dry-run` verified 6 canonical skill roots; `hook status` reported `antigravity before_compact=unsupported runtime_token_telemetry=UNKNOWN(host_owned)`; independent reviewer subagents executed live | `LIVE_RUNTIME_VERIFIED` |

## 3. Representative 8-Scenario Evaluation Corpus (`evals/workflows/context-intelligence/`)

| # | Scenario | Fixture | Deterministic Backing | Validation Status |
| --- | --- | --- | --- | --- |
| 1 | XS: single-file fix | `01-xs-single-file-fix.yaml` | `diff-scope` (`scoped`/`localized_scope`), Live-First tier 1 | `FIXTURE_VERIFIED` / `CLI_VERIFIED` |
| 2 | S: local refactor | `02-s-local-refactor.yaml` | `symbol-check`, `verify-run --reuse-from auto` (`SMOKE2` live hit) | `FIXTURE_VERIFIED` / `LIVE_RUNTIME_VERIFIED` (Antigravity CLI) |
| 3 | M: multi-file feature | `03-m-multi-file-feature.yaml` | `diff-scope` (`full`/`shared_contract_change`), `b3 context resolve` | `FIXTURE_VERIFIED` / `LIVE_RUNTIME_VERIFIED` (Antigravity CLI) |
| 4 | L: cross-module change | `04-l-cross-module-change.yaml` | `diff-scope` (`full`/`multi_module_code_change`), 7-field exploration contract | `FIXTURE_VERIFIED` / `CLI_VERIFIED` |
| 5 | Monorepo hierarchical context navigation | `05-monorepo-hierarchical-context.yaml` | `b3 context resolve` nested root discovery + `--host` precedence (`core_context_resolve_zero_git_and_noise_boundaries`, S2/S3) | `FIXTURE_VERIFIED` / `LIVE_RUNTIME_VERIFIED` (Antigravity CLI) |
| 6 | General chat without explicit B3 commands | `06-general-chat-no-command.yaml` | 0-Git `b3 context resolve` (bracketed `[id]` routes, non-escalation) | `FIXTURE_VERIFIED` / `CLI_VERIFIED` |
| 7 | Context resume and compaction | `07-context-resume-and-compaction.yaml` | `s35` + `s36` (isolated worktree `worker_root`, dispatch scope, fail-closed context errors) + S6 | `FIXTURE_VERIFIED` / `LIVE_RUNTIME_VERIFIED` (Antigravity CLI) |
| 8 | Concurrent subagent execution | `08-concurrent-subagent-execution.yaml` | `s27` + `s34` (`--inherit`) + `s35` + `s36` + `s31`/`s32`/`s33` (`run_intelligence`) + S7 live reviewer fan-out | `FIXTURE_VERIFIED` / `LIVE_RUNTIME_VERIFIED` (Antigravity subagents) |

## 4. Cross-Host Compatibility Classification

| Host | Adapter Sync / Install (`b3 sync`/`install`) | Native `b3 context resolve` / `guard` CLI | Hierarchical Context & Host Precedence (`--host`) | Compaction Hook (`BeforeCompact`) | Live Runtime & Telemetry |
| --- | --- | --- | --- | --- | --- |
| **Antigravity** (primary validation host) | `LIVE_RUNTIME_VERIFIED` (`--dry-run`) / `CLI_VERIFIED` (`adapters_and_hosts`) | `LIVE_RUNTIME_VERIFIED` (S1–S7) | `LIVE_RUNTIME_VERIFIED` (`--host antigravity`, `AGENTS.override.md > AGENTS.md`, bridge dedup) | `UNSUPPORTED_BY_HOST` | CLI & subagents `LIVE_RUNTIME_VERIFIED`; IDE hooks & billed tokens `UNKNOWN` / `NOT_VERIFIED` |
| **Cursor** | `CLI_VERIFIED` (`adapters_and_hosts`) | `CLI_VERIFIED` | `CLI_VERIFIED` / `FIXTURE_VERIFIED` (`--host cursor`, native rules fallback) | `UNSUPPORTED_BY_HOST` | `NOT_VERIFIED` |
| **Codex** | `CLI_VERIFIED` (`adapters_and_hosts`) | `CLI_VERIFIED` | `CLI_VERIFIED` / `FIXTURE_VERIFIED` (`--host codex`, `.agents/skills/` fallback) | `UNSUPPORTED_BY_HOST` | `NOT_VERIFIED` |
| **Claude Code** | `CLI_VERIFIED` (`adapters_and_hosts`) | `CLI_VERIFIED` | `CLI_VERIFIED` / `FIXTURE_VERIFIED` (`--host claude`, substantive `CLAUDE.md` + bridge dedup) | `CLI_VERIFIED` (`PreCompact` advisory fixture; live `NOT_VERIFIED`) | `NOT_VERIFIED` |

## 5. Remaining Risks, Uncertainties & Integration Status

- **Post-PR-#85 integration reconciled:** PR #85 (`feat/pr-comment-and-inherit`, `1a042d6`, `v2.3.2`) was merged into `feat/v2.4-adaptive-context`; all 3 additive conflicts (`evals/README.md` `414` fixtures, `tests/eval_contracts.rs`, `tests/run_intelligence.rs`) were resolved preserving 100% of PR #85 `b3 pr comment` and `--inherit` routing behavior, and full verification was regenerated on the reconciled baseline.
- **Unverified runtime telemetry & secondary hosts:** Live runtime token counts, billed cost, wall-clock LLM comparisons, live IDE hook interception, and interactive Cursor/Codex/Claude Code sessions remain `UNKNOWN` / `NOT_VERIFIED` and are not claimed as savings.
