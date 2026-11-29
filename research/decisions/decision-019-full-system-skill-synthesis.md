# Decision 019: Full-System Skill Synthesis, Progressive Disclosure & Context Optimization

**Status:** Accepted (`2026-11-29`, supersedes/extends skill-portfolio details in [decision-008](decision-008-skill-synthesis.md) where refined below)

## Context
Seven external agent-engineering repositories (`spec-kit`, `OpenSpec`, `superpowers`, `agents`, `cursor-plugins`, `agent-skills`, `architecture-skills`) were evaluated across 8 parallel read-only workstreams (`WS1`–`WS8`, with `researcher != verifier`) against B3 baseline `d766b78` (`24` canonical skills + `14` command-skills = `38`, `always_on_total = 15,674 B`, `max_always_on_cap = 15,777 B`).

## Decisions
1. **Add exactly one technology-neutral skill (`skills/engineering/performance-engineering/SKILL.md` + `references/benchmark-checklist.md`) — Canonical skills `24 -> 25` (`39` total `SKILL.md`):**
   - Existing perf skills (`react-performance`, `threejs-performance`, `nodejs-runtime`, `csharp-async`, `ef-core`, `api-design`) are stack-bound, `refactoring` explicitly excludes perf tuning, and `b3-performance-reviewer` only reviews diffs.
   - `performance-engineering` owns profiler-first measurement, algorithmic/memory/I-O/contention hierarchy, and statistical benchmark validity (`>= 5` alternating A/B runs, median + range, Amdahl sanity, noise-floor inconclusive gate).
2. **Reject domain skill sprawl (keep `ef-core`, place cross-stack domain & architecture depth in on-demand `references/*.md` at `+0 B` always-on):**
   - Rejected adding `database-engineering` or renaming `ef-core`; kept `ef-core` + added `ef-core/references/sql-and-migrations.md` for raw SQL/indexing/isolation/expand-contract DDL.
   - Added on-demand domain references: `api-design/references/reliability-and-idempotency.md`, `api-security/references/web-and-crypto-threats.md`, `nodejs-runtime/references/observability.md` (+ frozen-lockfile/CVE reachability in `nodejs-runtime/references/threats.md`).
   - Kept single architecture skill `simplest-correct` + added `simplest-correct/references/architecture-checklist.md` (deletion test, 2-adapter seam rule, 1-writer state, fail-open/closed, 4-rung fitness ladder, 3-test lightweight ADR gate) and sharpened `b3-architecture-reviewer.md`.
3. **Adaptive Spec-Driven Planning (`planning` + `clarification-gate.md` + `ship*`, preserving `XS/S` bypass):**
   - Added `planning/references/spec-planning.md` (behavioral ACs incl. negative/NFR, vague-NFR scan, `REQ/INV <-> Task <-> Check` traceability, `Consumes/Produces`), `<= 5` `Impact * Uncertainty` clarification sort, and selective mid-run delta invalidation in `ship.md` / `ship-resume.md` without introducing mandatory spec files.
4. **Strengthen Engineering Foundations & Tighten Context (`always_on_total` strictly reduced below `15,674 B` baseline):**
   - Upgraded `debugging` (backward stack trace, condition-based waiting, polluter bisection, post-fix defense-in-depth), `testing-strategy` (independent literal expectations, mutation check, AI test-padding bans), `verification` (baseline-vs-treatment artifact diff), `code-review` (5-pass removed-line invariant, blast-radius safety fact, outside-diff Ignorance vs Paranoia, AI-debt checks), `refactoring` (subtract-before-add, same-wave caller removal, `DEPRECATED`/`SIMPLIFIED` markers), `pr-feedback` (technical/YAGNI gate, resolved-thread/`updated_at` handling), and `research-engineering-patterns` (pinned SHA + per-subfolder license verification).
   - Tightened all verbose `SKILL.md` frontmatters so net `always_on_total` **decreases** even after adding `performance-engineering` (`< 15,674 B`), while preserving all trigger/exclusion clauses, quoted `: ` YAML values, zero `/b3-*` cross-command mentions, and zero retired-terminology regressions.

## Consequences
- Positive: Stronger planning traceability, non-UI performance benchmarking, architecture fitness rigor, cross-stack reliability/security/DB/observability depth, and lower always-on token consumption.
- Constraints: `tests/eval_contracts.rs` updates skill count `38 -> 39` and YAML count; `b3-reviewer.md`, `b3-fixer.md`, `static-analysis.md`, and `review-loop/strategy.md` retain required self-contained/size contracts verified by `cargo test` and `b3 context measure --strict`.
