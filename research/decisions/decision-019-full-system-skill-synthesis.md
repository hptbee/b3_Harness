# Decision 019: Full-System Skill Synthesis, Lifecycle Hardening & Context Optimization

**Status:** Accepted (`2026-11-29`, supersedes/extends skill-portfolio details in [decision-008](decision-008-skill-synthesis.md) where refined below)

## Context
Seven external agent-engineering repositories (`spec-kit`, `OpenSpec`, `superpowers`, `agents`, `cursor-plugins`, `agent-skills`, `architecture-skills`) were evaluated across **all 9 workstreams (`WS1`–`WS8` + `WS9` Independent Synthesis Review)** against B3 baseline (`d766b78` / `f3c6e15`, `24` canonical skills + `14` command-skills = `38`, `always_on_total = 15,674 B`, canonical cap `15,777 B`).

## Decisions
1. **Add exactly one technology-neutral skill (`skills/engineering/performance-engineering/SKILL.md` + `references/benchmark-checklist.md`) — Canonical skills `24 -> 25` (`39` total `SKILL.md`):**
   - Existing perf skills are stack-bound; `refactoring` excludes perf tuning; `b3-performance-reviewer` only reviews diffs.
   - `performance-engineering` owns profiler-first measurement, algorithmic/memory/I-O/contention hierarchy, and statistical benchmark validity (`>= 5` interleaved A/B runs, median + range, Amdahl ceiling, noise-floor inconclusive gate).
2. **Reject domain skill sprawl (keep `ef-core`, place cross-stack domain & architecture depth in on-demand `references/*.md` at `+0 B` always-on):**
   - Rejected `database-engineering` skill and renaming `ef-core`; kept `ef-core` + added `ef-core/references/sql-and-migrations.md`.
   - Added on-demand domain references: `api-design/references/reliability-and-idempotency.md`, `api-security/references/web-and-crypto-threats.md`, `nodejs-runtime/references/observability.md` (+ frozen-lockfile/CVE reachability in `threats.md`).
   - Kept single architecture skill `simplest-correct` + added `simplest-correct/references/architecture-checklist.md` (deletion test, 2-adapter seam rule, 1-writer state, fail-open/closed, 4-rung fitness ladder, 3-test lightweight ADR gate) and updated `b3-architecture-reviewer.md`.
3. **WS8 Task Decomposition, Effective-Contract Replanning (`F01`), Risk-Adaptive Parity (`F02`), & Single-Owner Artifacts (`F03`):**
   - **`KEEP` superior B3 scheduling:** 3-way dependency classification, continuous critical-path scheduling without artificial wave barriers, `TASK_VERIFIED != DEPENDENCY_OUTPUT_AVAILABLE`, and early shared-prereq extraction.
   - **`ADAPT` strategy selection (`spec-planning.md` §5, `planning/SKILL.md`):** Prefer vertical/behavior slices + early contract-first shared prereqs + risk-isolated `HIGH`/`CRITICAL` seams; reject horizontal layer splits and separate-per-task mandatory review bloat.
   - **Selective replanning (`ship.md`, `ship-resume.md` §3):** Replaced contradictory global version equality with effective-contract reconciliation (`fingerprint` + `reqs:`/`INV`/`Shared contracts` + transitive `Produces` + `watched_paths`): isolate invalidation + transitive dependents, halt/discard active workers executing outdated contracts, preserve unaffected verified work (`Ruling:` for minor formatting clarifies; `>50%` objective break -> new run; `>25%` tasks invalidated -> confirm Continue vs New run).
   - **Risk-adaptive consistency (`F02`):** `XS`/`S` bypass applies **only** when complexity, risk (`LOW`), and ambiguity permit; `XS`/`S` `HIGH`/`CRITICAL` tasks retain behavioral/negative ACs, traceability, Readiness Gate, `detailed` pre-code review, verification, and independent review (`SINGLE_AGENT_LIMIT`).
   - **Canonical artifact ownership (`F03`, `ship-templates.md`):** Removed duplicate `- status: pending` from `master-plan.md` (status belongs solely to `progress.md`), stabilized `plan_id` across `version` bumps (`plan_version` tracks version cleanly), and kept `progress.md ## Approach` `inline`-only (`approach/T00N.md` for `notes`/`detailed` only).
4. **Engineering Foundations, Single Canonical Test Suite (`F05`–`F06`), & Context Tightening (`15,674 -> 14,753 B`):**
   - Upgraded `debugging`, `testing-strategy`, `verification`, `code-review`, `refactoring`, `pr-feedback`, and `research-engineering-patterns`; tightened frontmatters (`-921 B` net after adding skill #25) preserving trigger precision, quoted `: ` YAML values, and zero `/b3-*` frontmatter mentions.
   - Consolidated context/frontmatter/provenance static assertions into `tests/eval_contracts.rs` (`F05`) without duplicate scanners or arbitrary caps, and added executed CLI lifecycle & decomposition scenario benchmarks (`f06_*`) in `tests/native_core_behaviors.rs`.

## Consequences
- Positive: Smaller always-on footprint (`14,753 B`), clean single-owner plan/progress/approach state, sound selective replanning without stale worker execution, and executed CLI behavioral coverage across all 9 F06 scenarios.
- Constraints: Live LLM host-UI activation and token/cost-per-verified-result remain `UNKNOWN` / `NOT_VERIFIED` until host benchmarking (`decision-005`).
