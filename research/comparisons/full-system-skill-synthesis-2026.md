# Full-System Skill Research Comparison (2026-11)

Evaluated 7 external repositories against B3 (`d766b78` / `f3c6e15` baseline, `15,674 B` always-on context, `24` canonical skills + `14` command-skills) across `WS1`–`WS9` under Core Value: **Maximum Engineering Quality × Maximum Safe Parallelism × Minimum Necessary Context × Minimum Total Cost per Verified Result**.

## Source Commits & Licenses
| Repository | Pinned Commit | License | Scope |
| --- | --- | --- | --- |
| `github/spec-kit` | `f2010547121b3351e4923fe467205079e4593a32` | MIT | WS1, WS7, WS8 |
| `Fission-AI/OpenSpec` | `bf31e0b5d18a225809daff8c65d2f081d5178c97` | MIT | WS1, WS7, WS8 |
| `obra/superpowers` | `22f0b463e7a5e579904dd6211a520321035526f7` | MIT | WS1, WS2, WS5, WS7, WS8 |
| `wshobson/agents` | `c96b5f6552dba32e4492307493ee613581430715` | MIT | WS2–WS8 |
| `cursor/plugins` | `4d5593ed7f5d978ab643800443aad3d8c131d289` | Root: None; `pstack`/`thermos`/`cursor-team-kit`: MIT | WS2–WS6, WS8 |
| `mblode/agent-skills` | `56bf97e8f6078bfada4c91c23fcf7c14b6e84a07` | MIT | WS2–WS8 |
| `cdvel/architecture-skills` | `fb1be75f5ba572f718a90e1a82dc34f0f543b7fb` | MIT | WS3, WS4, WS6, WS8 |

## WS1–WS9 Synthesis Classification Summary
| Workstream | Verdict | Canonical Owner | Provenance & Resolution Notes |
| --- | --- | --- | --- |
| WS1 Adaptive Spec Planning | **ADAPT** (+ **KEEP** crit-path; **REJECT** XS/S specs) | `planning/SKILL.md` (+ `references/spec-planning.md`), `clarification-gate.md` | Behavioral ACs, `<= 5` `Impact * Uncertainty` clarify sort, bidirectional `REQ/INV <-> Task <-> Check`, risk-adaptive parity (`>=M` or `>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL`) |
| WS2 Engineering Foundations | **ADAPT / CONSOLIDATE** | `debugging`, `testing-strategy` (`test-quality.md`), `verification`, `code-review` (`residue-checklist.md`), `problem-solving`, `pr-feedback`, `research-engineering-patterns` | Backward stack trace, condition waiting, literal/mutation/test-padding gates, removed-line invariant, baseline-vs-treatment diff, sub-plugin license verify |
| WS3 Performance Engineering | **ADOPT (Skill #25)** | `performance-engineering/SKILL.md` (+ `benchmark-checklist.md`), `b3-refactor`, `b3-performance-reviewer.md` | Only net skill add; funded by `WS7` trims (`always_on_total` strictly lower than baseline) |
| WS4 System Architecture | **ADAPT** (**REJECT** second arch skill & Clean/DDD/CQRS) | `simplest-correct/SKILL.md` (+ `architecture-checklist.md`), `b3-architecture-reviewer.md` | Deletion test, 2-adapter seam, 1-writer state, fail-open/closed, 4-rung fitness ladder, 3-test ADR gate |
| WS5 Gardening & Dedup | **CONSOLIDATE / ADAPT** (**REJECT** standalone tidy/auto-rules) | `refactoring/SKILL.md`, `residue-checklist.md`, `static-analysis.md`, `b3-{refactor,audit}` | Subtract-before-add, same-wave caller deletion, guardrail promotion, consolidated test & context checks (`F05`) |
| WS6 Domain Coverage | **ADAPT** via refs (**REJECT** `database-engineering` skill) | `ef-core` (`sql-and-migrations.md`), `api-design` (`reliability-and-idempotency.md`), `api-security` (`web-and-crypto-threats.md`), `nodejs-runtime` (`observability.md`, `threats.md`), `csharp-async` | `+0 B` always-on impact (`Option 6C`) |
| WS7 Activation & Context | **ADAPT** (`15,674 B -> 14,753 B`) | All `39` `SKILL.md` frontmatters, `eval_contracts.rs`, `evals/` | Single canonical `15,777 B` cap & frontmatter checks consolidated in `eval_contracts.rs` (`F05`) |
| WS8 Decomposition & Lifecycle | **KEEP + ADAPT** (**REJECT** horizontal/barrier/delta engines) | `planning/SKILL.md`, `spec-planning.md` §5, `ship.md`, `ship-resume.md`, `ship-templates.md`, `tests/native_core_behaviors.rs` | `KEEP` 3-way deps, continuous critical-path dispatch, `output_ready != integrated`; `ADAPT` vertical+contract-first+risk-isolated selection, effective-contract selective replanning (`F01`), active-worker halt on outdated contracts, single-owner artifacts (`F03`), executed `f06_*` suite |
| WS9 Independent Synthesis Review | **VERIFIED** | Independent `b3-reviewer`, `b3-architecture-reviewer`, `b3-security-reviewer`, `b3-performance-reviewer` | Challenged skill bloat (`database-engineering` rejected), enforced byte caps & `eval_contracts` consolidation, verified F01–F06 fixes (`NO_BLOCKING_FINDINGS`) |

## WS8 Decomposition Strategy Evaluation (7 Strategies)
| Strategy | Strength / Cost Profile | Verdict | Canonical Role in B3 |
| --- | --- | --- | --- |
| Vertical-slice | High cohesion, slice rollback, low integration cost | **ADAPT** | Default task slice for multi-feature `>=M` work (`planning/SKILL.md`, `spec-planning.md`) |
| Behavior-driven | 1:1 scenario-to-AC/check, isolates unmet scenarios | **ADAPT** | Scoping positive/negative/boundary ACs in `spec-planning.md` |
| Contract-first | Brief upstream prereq unlocks wide low-coupling fan-out | **ADAPT** | Early shared type/schema prereq (`Consumes/Produces`, read-only consumers) |
| Module-based | Clean `files` ownership under disjoint packages/dirs | **KEEP** | Monorepo/multi-package refactors (`SHARED_DISJOINT_WRITES`) |
| Dependency-driven | Minimizes wait/rework via 3-way DAG without wave barriers | **KEEP** | Superior B3 baseline in `dispatch-naming.md` (`depends_on`, RW, integration constraint) |
| Risk-driven | Concentrates `detailed`/review budget on `HIGH`/`CRITICAL` | **KEEP / EXTEND** | Enforced even on `XS`/`S` `HIGH`/`CRITICAL` tasks (`F02`) |
| Verification-driven | Halts propagation early at unit gate; avoids proxy checks | **ADAPT** | Per-unit `verify-run` + `type-check != behavior` / non-lying check guard |
