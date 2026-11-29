# Full-System Skill Research Comparison (2026-11)

Evaluated 7 external repositories against B3 (`d766b78` baseline, `15,674 B` always-on context, `24` canonical skills + `14` command-skills) across WS1–WS8 under Core Value: **Maximum Engineering Quality × Maximum Safe Parallelism × Minimum Necessary Context × Minimum Total Cost per Verified Result**.

## Source Commits & Licenses
| Repository | Pinned Commit | License | Scope |
| --- | --- | --- | --- |
| `github/spec-kit` | `f2010547121b3351e4923fe467205079e4593a32` | MIT | WS1, WS7 |
| `Fission-AI/OpenSpec` | `bf31e0b5d18a225809daff8c65d2f081d5178c97` | MIT | WS1, WS7 |
| `obra/superpowers` | `22f0b463e7a5e579904dd6211a520321035526f7` | MIT | WS1, WS2, WS5, WS7 |
| `wshobson/agents` | `c96b5f6552dba32e4492307493ee613581430715` | MIT | WS2–WS7 |
| `cursor/plugins` | `4d5593ed7f5d978ab643800443aad3d8c131d289` | Root: None; `pstack`/`thermos`/`cursor-team-kit`: MIT | WS2–WS6 |
| `mblode/agent-skills` | `56bf97e8f6078bfada4c91c23fcf7c14b6e84a07` | MIT | WS2–WS7 |
| `cdvel/architecture-skills` | `fb1be75f5ba572f718a90e1a82dc34f0f543b7fb` | MIT | WS3, WS4, WS6 |

## WS1–WS8 Synthesis Classification Summary
| Workstream | Verdict | Canonical Owner | Provenance & Challenge Notes |
| --- | --- | --- | --- |
| WS1 Adaptive Planning | **ADAPT** (+ **KEEP** 3-way crit-path; **REJECT** XS/S mandatory specs) | `planning/SKILL.md` (+ `references/spec-planning.md`), `clarification-gate.md`, `ship.md`, `ship-resume.md`, `ship-templates.md` | Preserve `<=4,000 B` planning, `<=5,800 B` clarification, `<=6,000 B` templates+resume, & all required `eval_contracts.rs` tokens |
| WS2 Engineering Foundations | **ADAPT / CONSOLIDATE** | `debugging`, `testing-strategy` (+ `test-quality.md`), `verification`, `code-review` (+ `residue-checklist.md`), `problem-solving`, `pr-feedback`, `research-engineering-patterns` | Backward stack trace, condition waiting, differential matrix, mutation/test-padding gate, removed-line invariant, baseline-vs-treatment diff, sub-plugin license verify |
| WS3 Performance Engineering | **ADOPT (New Skill #25)** | `skills/engineering/performance-engineering/SKILL.md` (+ `references/benchmark-checklist.md`), wired to `b3-refactor` & `b3-performance-reviewer` | Only net skill addition; funded via WS7 frontmatter trims so `always_on_total` still decreases (`<=15,674 B`) |
| WS4 System Architecture | **ADAPT** (**REJECT** second arch skill & Clean/DDD/CQRS defaults) | `simplest-correct/SKILL.md` (+ `references/architecture-checklist.md`), `agents/b3-architecture-reviewer.md` | Deletion test, 2-adapter seam rule, 1-writer state, blast-radius/fail-mode, 4-rung fitness ladder, 3-test ADR gate; keep `static-analysis.md` uncoupled |
| WS5 Gardening & Dedup | **CONSOLIDATE / ADAPT** (**REJECT** standalone tidy/audit skills & auto-rules) | `refactoring/SKILL.md`, `residue-checklist.md`, `code-review/SKILL.md`, `verification/SKILL.md`, `static-analysis.md` (`<=6,500 B` cap), `commands/b3-{refactor,audit}.md` | Preserve `eval_contracts.rs` self-containment in `b3-reviewer.md` / `b3-fixer.md` & `strategy.md <=5,200 B` |
| WS6 Domain Coverage | **ADAPT** via refs (**REJECT** `database-engineering` skill & `ef-core` rename per WS8) | `ef-core` (+ `references/sql-and-migrations.md`), `api-design` (+ `references/reliability-and-idempotency.md`), `api-security` (+ `references/web-and-crypto-threats.md`), `nodejs-runtime` (+ `references/observability.md` & `threats.md`), `csharp-async` | `+0 B` always-on impact; covers TOCTOU/CAS/idempotency, SQL/migrations/isolation, lockfiles/CVE reachability, structured observability, cross-stack crypto/injection, timeouts/retries/outbox |
| WS7 Activation & Context | **ADAPT** (`always_on_total` reduced despite +1 skill) | All `SKILL.md` frontmatters + `skills/README.md` + `evals/` | Rewording descriptions saves ~1 KB always-on while keeping all triggers, `Not for` bounds, `: ` quoting, 0 `/b3-*` cross-mentions, and 0 retired-terminology regressions |
| WS8 Independent Challenge | **VERIFIED** (after fixing C006/C007 citations & DB rejection) | Parent + fresh verifiers (`b3-verify-ws8` + `b3-architecture-reviewer`) | Blocked `database-engineering` skill sprawl, prevented `eval_contracts.rs` substring/size breakage, and enforced sub-plugin MIT provenance |
