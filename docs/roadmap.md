# B3 Roadmap — Multi-Host, Host-Neutral, Cost-Aware Engineering Harness

**Status:** Direction and acceptance criteria, not a claim that all phases are implemented. This is the single canonical roadmap for B3; architecture and current maturity are documented separately in [architecture.md](architecture.md) and [system-lifecycle.md](system-lifecycle.md).

## North star

**Deliver verified engineering work with the least practical total token/context cost, latency, retries, and human intervention — without weakening correctness, security, or review independence.**

B3 began as a lightweight way to make everyday coding agents more efficient under constrained model usage. Success means better **verified work per total execution cost** and developer throughput, not more guards, skills, subagents, or framework layers.

- **Today:** Multi-host daily workflow across **Cursor**, **Codex**, and **Antigravity** (plus the supported **Claude Code** adapter), preserving canonical skills, commands, review-loop, and the deterministic Rust `b3` core without host lock-in.
- **Future:** Allow additional coding-agent CLIs or runtimes to consume B3 through a small, public, capability-oriented boundary. Private or custom adapters remain outside this public repository.
- **Not the default goal:** Build a new model gateway, IDE, standalone coding agent, or standalone agent runtime merely to replace an existing host. Hosts own LLM execution.

## Current baseline (implemented vs. planned / unverified)

| Area | Current position |
| --- | --- |
| Native deterministic execution | **Implemented:** Rust `b3` handles guards, verification, typed config/routing (`b3 config`), context measurement, PR checks, adapter sync, and installation (`0` LLM tokens for deterministic checks). |
| Host-neutral guidance & adapters | **Implemented:** Canonical rules/skills/commands with adapters for **Cursor**, **Codex**, **Antigravity**, and **Claude Code**. |
| Orchestration procedures | **Implemented as host-executed guidance:** `/b3-ship`, `/b3-research-ship`, and review-loop procedures run inside the active host; B3 is **not** a standalone agent scheduler. |
| Context/cost discipline | **Implemented statically & in local CLI only:** Static context budgets (`b3 context measure --strict`, `telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`), `[context]` packet budgeting (`mode = "adaptive" \| "native"`, `packet_max_bytes`, `B3_CONTEXT_MODE`), `verify-run` bounded failure excerpts (`512 B`/line, `8192 B` total, lossless raw logs), `context-engineering` non-command routing, `run-check --resume-packet`, `context-cache --action check --reuse-from`, and Claude `PreCompact` -> `BeforeCompact` advisory (`b3 hook status` reports `runtime_token_telemetry=UNKNOWN(host_owned)`); **runtime token/cost savings remain unmeasured**. |
| Agent runtime API | **Not implemented:** Model sessions, model API calls, tool-use loops, and standalone scheduling remain responsibilities of the active host. |
| Real-host acceptance & telemetry | **`NOT_VERIFIED` at runtime:** Live slash-command/skill discovery, live IDE `PreCompact`/tool hook execution, end-to-end host outcomes, cross-host runtime cost telemetry, and alternative runtime integrations require explicit live validation; do not infer them from filesystem, adapter-sync, or CLI tests. |

### Context-Optimization Roadmap Progress (PRs `0A`, `0B`, `1`–`6`)

- **Implemented (`0A`, `0B`, `1`–`6`):** `0A` authorized ORM skill removal (preserving cross-stack DB invariants); `0B` hardened `b3 context measure --strict` (`telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`) + `verify-run` `512 B`/`8192 B` bounded excerpts with lossless raw logs; `1` command-independent `context-engineering` skill + 3-bucket fixtures + routing cues; `2` `[context]` TOML/`B3_CONTEXT_MODE` config + adaptive `run-check --packet`; `3` minimal validated `run-check --resume-packet` (`compact`/`json`); `4` read-only `context-cache --action check --reuse-from` (`CONTEXT_REUSE_HIT`/`CONTEXT_REUSE_MISS`); `5` Claude `PreCompact` -> `EventKind::BeforeCompact` read-only advisory + `b3 hook status` capability matrix (`runtime_token_telemetry=UNKNOWN(host_owned)`); `6` cross-command/cross-skill audit, canonical doc/reference alignment, and roadmap contract tests.
- **v2.1 Intelligent Minimalism (`decision-020`):** Completed evidence-gated domain skill consolidation (`29 -> 25` canonical skills, `39` total `SKILL.md`: `react-hooks` merged into `react-components`, `aspnet-core` + `csharp-async` merged into `dotnet-backend`, and `threejs/*` merged into `threejs`), tightened frontmatters and command/agent prose (static bytes != runtime tokens; measure live totals via `b3 context measure --strict`), and hardened `b3 sync --verify-only` to fail closed on stale flat-index skill junctions. `nodejs-runtime`, `react-performance`, and `typescript-contracts` remain retained (`typescript-contracts` removal `DEFER`red pending live behavioral evidence); live IDE activation, live hooks, and paired host runtime token benchmarks remain **`NOT_VERIFIED`**.
- **v2.2 Execution Reliability & Efficiency (`v2.2.0`, `f3348ac`):** Released `v2.2.0` (`f3348ac`): enforced the shared-WT commit barrier in `src/guard/precommit.rs` (`active_shared_dispatches_for_repo` blocks commits while `SHARED_DISJOINT_WRITES` peers run, validates `GIT_*` overrides, and fails closed on missing run directories), blocked `new-run`/`adopt-run` ownership replacement while active dispatches remain, enforced `REVIEWED`-with-unresolved-findings rejection in `src/guard/ledger.rs`, clarified shared port/DB/build-dir side-effect serialization (`dispatch-naming.md`, `static-analysis.md`), added minimal environment discovery & live instance binding (`runtime-verification.md`), and recorded targeted Antigravity `/b3-ship` acceptance (`research/validation/antigravity-host-v1.md`) while keeping live billed tokens, IDE hooks, and cross-host parity explicitly `UNKNOWN` / `NOT_VERIFIED` (`0` always-on budget warnings via `b3 context measure --strict`).
- **v2.3 / v2.3.1 Production Readiness, Environment Engineering & Adaptive Routing (`v2.3.1`, `bb35e62`):** Completed v2.3 release/version integrity (`.github/workflows/release.yml` validates `Cargo.toml`/`Cargo.lock`/tag parity and native runner OS/arch; bootstrap scripts enforce exact pinned `--version` + 5 s bounded smoke check and cross-target `--dry-run`-only enforcement), adapter install/rollback/user-file preservation (preserving user-modified `.cursor/README.md`, warning on `B3_HOME` version mismatch, and surfacing actionable `[state]`/`B3Home`/corrupt-manifest diagnostics), critical-path `run-check` scheduling (`graph.eligible_ids` priority order preserved in `DagReconcileOutcome::eligible_candidates` + actionable pointer recovery hints), and v2.3.1 adaptive model & reasoning effort routing (`#83`, `#84`). Live tagged release runs, live IDE hooks, cross-host runtime execution (Cursor/Codex/Claude), and billed token telemetry remain **`NOT_VERIFIED`** / `UNKNOWN`.
- **v2.4 / v2.4.1 Adaptive Execution & Context Intelligence (`v2.4.0` `#86` `854036b`, `decision-022`; `v2.4.1` `99d52f1`; prior Runtime Portability T001 deferred per `decision-021`):** Landed minimum-context verified delivery without architectural bloat: pure-FS 0-Git hierarchical instruction discovery & advisory path-derived skill hints (`b3 context resolve` + `run-check --packet`/`--resume-packet` integration), adaptive verification optimization (`diff-scope` `recommended_verify_scope` + cached/auto `verify-run --reuse-from`), 5-tier live-first code navigation, unified context noise reduction (non-security discovery defaults preserving source/contracts/secrets), adaptive inline-vs-scout exploration with a 7-field output contract, human-reviewed lesson-candidate hygiene (automated Stop-hook extraction explicitly `DEFER`red), and v2.4.1 full-system security/correctness hardening across guards, run state, context/hooks, PR lifecycle, and adapters. Runtime Portability & External CLI Control remains conditional Phase 6 work (**DEFERRED** per `decision-021` without an arbitrary future version number) until a concrete external runtime demonstrates an unmet need. Live IDE activation, live hooks, and billed runtime token telemetry remain **`NOT_VERIFIED`** / `UNKNOWN`.
- **v2.4.5 Review Intelligence & Convergence:** Added `S0` coverage & truncated/incomplete-scope detection, 4-axis analytical finding lineage (`Origin`, `Discovery`, `Relationship`, `Evidence`), root-cause sibling expansion & batch-fixing discipline, trajectory-based convergence & oscillation breakers (`review-loop/convergence.md`), cross-stage review reuse without `HEAD`-only staleness bugs, fail-closed optional `[review] bugbot = "off" | "auto" | "required"` config & `review-ledger --bugbot-status` gate (`src/config.rs`, `src/guard/ledger.rs`), Cursor personal rule migration guidance, and deterministic 72-scenario + 13-round replay regression tests (`always_on_total` unchanged at `13,779 B`, `0` warnings). Live Cursor Bugbot runtime, live IDE hooks, and billed runtime token telemetry remain **`NOT_VERIFIED`** / `UNKNOWN`.

## Delivery phases

### Phase 1 (P0) — Repository stabilization & multi-host baseline reliability (in progress)

**Build:** Keep the native Rust `b3` core, adapter sync, and existing host workflows reliable. Maintain clean CI across `fast-gate` (`ubuntu-latest`) and the `verify` matrix (`macos-latest`, `windows-latest`) and resolve regressions before adding architectural scope. Define a reproducible XS/S/M/L/XL/XXL task corpus with frozen starting Git SHAs, acceptance criteria, and allowed scope.

**Exit evidence:** Green cross-OS CI and reproducible corpus task specifications ready for paired baseline runs across active hosts.

### Phase 2 — Multi-host dogfooding (Cursor, Codex, Antigravity + Claude Code parity) (planned)

**Build:** Exercise daily B3 workflows (`/b3-plan`, `/b3-implement`, `/b3-debug`, `/b3-review`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, PR commands) on real tasks across **Cursor**, **Codex**, and **Antigravity**, while maintaining parity for the supported **Claude Code** adapter. Capture real-host friction, discovery mismatches, and adapter gaps.

**Exit evidence:** Recorded real-host session notes and verified adapter fixes grounded in observed host behavior rather than static file checks alone.

### Phase 3 — Cross-host baseline measurement (planned)

**Build:** Capture a *same-host, same-model, same-task* baseline with and without B3 on the XS..XXL corpus across active hosts where telemetry is accessible.

**Exit evidence:** Recorded inputs, model/settings, starting SHAs, completed acceptance criteria, actual token/billed usage when exposed (`UNKNOWN` when telemetry is unavailable), wall-clock latency, retries, review/fixer passes, and human interventions. Separate observed telemetry from static byte approximations.

### Phase 4 (P1) — Adaptive execution, context intelligence & cost-aware optimization (v2.4.0 merged; v2.4.1 stabilizing)

**Build:** Optimize **verified work per total execution cost**—hierarchical directory-local context selection (`b3 context resolve`, bounded task/resume packets), adaptive verification scope & receipt reuse (`diff-scope` scope recommendation, `verify-run --reuse-from auto`), intelligent path-aware skill routing with graceful fallback, live-first code navigation, context noise reduction, adaptive inline-vs-scout exploration, delta-first review, and verified cache reuse. Keep cheap tasks inline, isolate only when risk requires, and use deterministic `b3` checks instead of model calls where equivalent.

**Exit evidence:** Paired end-to-end comparison shows lower *total execution cost per verified completed task* (or better verified outcomes at justified cost) without increasing false `PASS`, security failures, or human recovery. Simplify or remove optimizations that cost more than they save. Report by task size; zero invented percentage targets.

### Phase 5 — Production readiness & versioned release hardening (in progress)

**Build:** Harden versioned `v*.*.*` binary releases, cross-target checksum/bootstrap verification, upgrade/rollback safety, adapter sync ergonomics, and regression gates so B3 operates dependably as a released multi-host engineering harness (v2.3 release/version integrity, pinned `--version` + 5 s bootstrap smoke check, user-file preservation, diagnostics, and critical-path scheduling landed; live tagged release run and live IDE verification remain **`NOT_VERIFIED`**).

**Exit evidence:** Reproducible tagged release verification across all supported target triples and clean install/upgrade smoke evidence.

### Phase 6 (P2–P3, conditional — DEFERRED per `decision-021`) — Minimal external CLI runtime boundary & selective standalone runtime

**Status:** **DEFERRED** (T001 entry gate unmet per [`decision-021`](../research/decisions/decision-021-v2-4-runtime-portability-defer.md); no future version number assigned). Revisit only when a concrete, authorized external coding-agent CLI/runtime demonstrates an unmet workflow requirement.

**Trigger (P2 — Minimal external runtime boundary):** A real external coding-agent CLI/runtime must execute a B3 workflow outside existing host adapters. Do not implement ahead of an actual integration need.

- **Build (P2):** Specify the smallest capability-oriented boundary the workflow needs (e.g., launch task, observe events/status, cancel, optional resume, optional usage reports) with explicit unsupported-capability reporting, validated against a public mock/fake adapter. Keep `src/guard/` and canonical guidance independent of runtime-specific APIs, credentials, and model identifiers.
- **Exit evidence (P2):** One existing workflow completes unchanged via the mock adapter with correct failure/permission handling; do not claim real-runtime compatibility from mocks alone.

**Trigger (P3 — Selective host validation & optional standalone runtime):** A permitted external runtime is available in an authorized environment, or existing hosts/adapters fail a demonstrated, measured requirement.

- **Build (P3):** Run the same task corpus and evidence contracts on the alternative runtime, keeping sensitive operational adapters in the authorized environment and recording only generic lessons publicly. Build a standalone model/tool/session runtime **only** when existing hosts and adapters cannot meet a demonstrated need and measured benefits exceed operational/security maintenance cost (optional decision, **not** a committed roadmap phase).
- **Exit evidence (P3):** Real-host acceptance demonstrates correct dispatch, tool permissions, cancel/resume where supported, usage visibility, and verified outcomes with measured cost. An alternative host becomes supported only after evidence, not by declaration.

## Evaluation and decision rules

- Compare **host without B3** vs. **same host with B3** first; then compare alternative runtime integrations separately. Do not attribute differences between distinct models to the harness.
- Capture all orchestrator, builder, reviewer, fixer, retry, verification, and integration overhead. Core indicators: verified completion, total tokens/usage, cost per verified completed task, wall-clock latency, defect/regression rate, and human intervention count.
- If usage is unavailable, report `UNKNOWN` and measure observable proxies separately; static character-to-token estimates are not billed token measurements.
- Treat quality and security as constraints. A faster or cheaper unverified result is not a win.
- Prefer removing duplicated guard paths or redundant prompts to adding new frameworks. A single observed incident does not justify a permanent universal rule.
- Do not publish proprietary CLI specs, credentials, endpoints, source code, usage logs, or company-specific adapters in this repository.

**Measurement details:** [evaluation.md](evaluation.md). **Governing principles:** [engineering-philosophy.md](engineering-philosophy.md). **Current maturity:** [system-lifecycle.md](system-lifecycle.md).
