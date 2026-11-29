# Full-System Skill Research Comparison (2026-11)

Evaluated 7 external repositories against B3 (`d766b78` / `f3c6e15` baseline, `15,674 B` always-on context, `24` canonical skills + `14` command-skills) across `WS1`–`WS9` and the **WS-G Portfolio Reassessment** (`researcher != verifier`, `b3-architecture-reviewer` + `self` challenger) under Core Value: **Maximum Engineering Quality × Maximum Safe Parallelism × Minimum Necessary Context × Minimum Total Cost per Verified Result**.

WS-G removed the arbitrary "1 new skill only" cap in favor of non-overlapping boundary clarity, expanding canonical skills from `25 -> 29` (`43` total `SKILL.md` = `29` canonical + `14` command-skills), while Step 3 updates `tests/eval_contracts.rs` and YAML eval fixtures from `385 -> 409` (`+24`, `2/2/2` per new skill) and re-verifies `always_on_total <= 15,777 B`.

## Source Commits & Licenses
| Repository | Pinned Commit | License | Scope |
| --- | --- | --- | --- |
| `github/spec-kit` | `f2010547121b3351e4923fe467205079e4593a32` | MIT | WS1, WS7, WS8, WS-A/WS-B |
| `Fission-AI/OpenSpec` | `bf31e0b5d18a225809daff8c65d2f081d5178c97` | MIT | WS1, WS7, WS8, WS-A/WS-B |
| `obra/superpowers` | `22f0b463e7a5e579904dd6211a520321035526f7` | MIT | WS1, WS2, WS5, WS7, WS8 |
| `wshobson/agents` | `c96b5f6552dba32e4492307493ee613581430715` | MIT | WS2–WS8, WS-C/D/E |
| `cursor/plugins` | `4d5593ed7f5d978ab643800443aad3d8c131d289` | Root: None; `pstack`/`thermos`/`cursor-team-kit`: MIT | WS2–WS6, WS8 |
| `mblode/agent-skills` | `56bf97e8f6078bfada4c91c23fcf7c14b6e84a07` | MIT | WS2–WS8, WS-E |
| `cdvel/architecture-skills` | `fb1be75f5ba572f718a90e1a82dc34f0f543b7fb` | MIT | WS3, WS4, WS6, WS8, WS-C |

## WS1–WS9 + WS-G Synthesis Classification Summary
| Workstream | Verdict | Canonical Owner | Provenance & Resolution Notes |
| --- | --- | --- | --- |
| WS1 Adaptive Spec Planning (`WS-A` + `WS-B`) | **SPLIT / NEW + IMPROVE** (**REJECT** mandatory `spec.md` engines & XS/S bloat) | `specification-engineering/SKILL.md` (+ `references/spec-checklist.md`), `planning/SKILL.md` (+ `references/decomposition-strategies.md`), `clarification-gate.md` | Absorbs WHAT/WHY from deleted `planning/references/spec-planning.md` §§1–3 into `specification-engineering` (supports spec-only requests without mandatory `spec.md` files); `planning` owns HOW/order/3-way deps/critical path (`decomposition-strategies.md`) |
| WS2 Engineering Foundations | **ADAPT / CONSOLIDATE** | `debugging`, `testing-strategy` (`test-quality.md`), `verification` (`runtime-verification.md`), `code-review` (`residue-checklist.md`), `problem-solving`, `pr-feedback`, `research-engineering-patterns` | Backward stack trace, condition waiting, literal/mutation/test-padding gates, removed-line invariant, baseline-vs-treatment diff, sub-plugin license verify; `WS-E4` strengthens runtime verification in `verification` + `testing-strategy` |
| WS3 Performance Engineering | **ADOPT (Skill #25)** | `performance-engineering/SKILL.md` (+ `benchmark-checklist.md`), `b3-refactor`, `b3-performance-reviewer.md` | Tech-neutral profiler-first perf & A/B benchmark skill; funded by `WS7` frontmatter trims (`15,674 -> 14,753 B` after skill #25) |
| WS4 System Architecture (`WS-C`) | **IMPROVE** (**REJECT NEW** / **DEFER** second arch skill) | `simplest-correct/SKILL.md` (+ `architecture-checklist.md`), `b3-architecture-reviewer.md` | Deletion test, 2-adapter seam, 1-writer state, fail-open/closed, 4-rung fitness ladder, 3-test ADR gate; avoids collision with `simplest-correct` FM & `8,500 B` agent cap |
| WS5 Gardening & Dedup (`WS-E3` + `WS-E5`) | **KEEP + REFERENCE** (**REJECT NEW** standalone tidy/deps/auto-rules) | `refactoring/SKILL.md` (+ `references/dependency-hygiene.md`), `residue-checklist.md`, `static-analysis.md`, `b3-{refactor,audit}` | `WS-E3` moves dependency hygiene from `nodejs-runtime/references/threats.md` to shared `refactoring/references/dependency-hygiene.md` (linked from `refactoring`, `api-security`, `threats.md`, `static-analysis.md`); `WS-E5` keeps `0 B` gardening |
| WS6 Domain & Cross-Stack Coverage (`WS-D`, `WS-E1`, `WS-E2`) | **ADAPT via 3 NEW Skills (`#27–#29`)** | `database-engineering` (`sql-and-migrations.md`), `observability-reliability`, `concurrency-safety`, `api-design`, `api-security`, `nodejs-runtime`, `csharp-async`, `ef-core` | `database-engineering` moves `sql-and-migrations.md` out of `ef-core` + adds pooling & PITR/restore safety; `observability-reliability` breaks `csharp-async -> nodejs-runtime/references/observability.md` coupling & decouples outbound resilience/DLQ/outbox from `api-design`; `concurrency-safety` covers cross-stack races/TOCTOU/CAS/lock ordering |
| WS7 Activation & Context | **ADAPT** (`14,753 B` after #25; Step 3 checks `43` `SKILL.md` <= `15,777 B`) | All `43` `SKILL.md` frontmatters (`29` canonical + `14` command-skills), `eval_contracts.rs`, `evals/` (`385 -> 409`) | Single canonical `15,777 B` cap & frontmatter checks consolidated in `eval_contracts.rs` (`F05`); `+24` fixtures (`2/2/2` per new skill) in Step 3 |
| WS8 Decomposition & Lifecycle (`WS-B`) | **KEEP + IMPROVE** (**REJECT** horizontal/barrier/delta engines) | `planning/SKILL.md`, `decomposition-strategies.md`, `ship.md`, `ship-templates.md`, `ship-resume.md`, `tests/native_core_behaviors.rs` | `KEEP` 3-way deps, continuous critical-path dispatch, `output_ready != integrated`; `IMPROVE` Markdown-only `ship.md`/`ship-templates.md` (`active_tasks`, §2 `integration` rule, `Context Packet` schema, `BATCH`/`Finalize` alignment), effective-contract selective replanning (`F01`), single-owner artifacts (`F03`), `src/guard/` & `research-ship*` untouched |
| WS9 Independent Synthesis Review | **VERIFIED** | Independent `b3-reviewer`, `b3-architecture-reviewer`, `b3-security-reviewer`, `b3-performance-reviewer`, `self` challenger | Initial `WS9` verified `F01`–`F06` (`NO_BLOCKING_FINDINGS`); WS-G reassessment (`researcher != verifier`, `b3-architecture-reviewer` + `self` challenger) converged on `25 -> 29` canonical skills while rejecting `WS-C`/`WS-E3`/`WS-E4` duplicate skills |

## Full Portfolio Reassessment Matrix (25 Existing + 7 Evaluated Candidate Capabilities)

Classification legend: `KEEP | IMPROVE | SPLIT | MERGE | NEW | REFERENCE | REMOVE | DEFER`.

### A. Existing Canonical Skills (`25`)
| # | Existing Skill (`skills/...`) | Verdict | Rationale & Boundary Resolution |
| --- | --- | --- | --- |
| 1 | `engineering/research-engineering-patterns` | **KEEP** | External pattern adopt/reject/provenance discipline; upgraded in WS2 |
| 2 | `engineering/verification` | **IMPROVE** | `WS-E4`: absorbs runtime/live verification depth via `+ references/runtime-verification.md`; avoids trigger collision with a separate `application-verification` skill |
| 3 | `engineering/problem-solving` | **KEEP** | Default end-to-end execution loop (`Scope -> Plan -> Build -> Verify`) |
| 4 | `engineering/code-review` | **KEEP** | Single-pass evidence-based diff/PR/audit review (`residue-checklist.md`, `baseline-audit.md`) |
| 5 | `engineering/debugging` | **KEEP** | Broken-invariant root-cause discipline, backward trace, sibling sweep |
| 6 | `engineering/testing-strategy` | **IMPROVE** | `WS-E4`: aligned with runtime/behavioral verification alongside `test-quality.md` (no TDD iron law) |
| 7 | `engineering/planning` | **IMPROVE** | `WS-B`: owns HOW/order/3-way deps/critical path via `planning/SKILL.md` + `references/decomposition-strategies.md`; deletes `spec-planning.md` (WHAT/WHY moves to `specification-engineering`) |
| 8 | `engineering/refactoring` | **IMPROVE** | `WS-E3` links shared `references/dependency-hygiene.md`; `WS-E5` keeps `0 B` gardening via `refactoring` + `residue-checklist.md` + `static-analysis.md` |
| 9 | `engineering/performance-engineering` | **KEEP** | Added as Skill #25 in WS3; profiler-first optimization & A/B benchmarking outside React/Three.js |
| 10 | `engineering/pr-feedback` | **KEEP** | PR thread resolution, reply, and review-comment publication lifecycle |
| 11 | `frontend/react-components` | **KEEP** | Component hierarchy, state ownership, composition, forms |
| 12 | `frontend/react-hooks` | **KEEP** | Effects, dependencies, derived state, stale closures, async UI effects |
| 13 | `frontend/typescript-contracts` | **KEEP** | Narrowing, unions, generics, DTO vs domain types, runtime boundary validation |
| 14 | `frontend/react-performance` | **KEEP** | React/Next waterfalls, bundle size, re-renders, large lists (after measure) |
| 15 | `frontend/accessibility` | **KEEP** | WCAG AA keyboard, labels, names, contrast, focus, forms, images |
| 16 | `backend/nodejs-runtime` | **SPLIT** | Moves `references/observability.md` out to `observability-reliability` and dependency-hygiene content from `references/threats.md` to `refactoring/references/dependency-hygiene.md` (linking back); retains Node event loop, streams, backpressure, shutdown |
| 17 | `backend/api-design` | **SPLIT** | Decouples outbound timeouts, retries, circuit breakers, DLQ, and outbox into `observability-reliability`; retains HTTP/REST contracts, ProblemDetails, pagination, webhook/idempotency API surface |
| 18 | `backend/api-security` | **IMPROVE** | Links shared `refactoring/references/dependency-hygiene.md` alongside `references/web-and-crypto-threats.md` |
| 19 | `backend/csharp-async` | **IMPROVE** | Breaks cross-domain coupling to `nodejs-runtime/references/observability.md` (routes telemetry/resilience to `observability-reliability`, cross-stack races to `concurrency-safety`) |
| 20 | `backend/aspnet-core` | **KEEP** | ASP.NET Core DI lifetimes, middleware order, Options, hosting, ProblemDetails |
| 21 | `backend/ef-core` | **SPLIT** | Deletes `ef-core/references/sql-and-migrations.md` (moved to `database-engineering`); retains EF Core LINQ, tracking, `Include`/N+1, projections, EF migrations |
| 22 | `architecture/simplest-correct` | **IMPROVE** | `WS-C`: strengthened in place (+ `architecture-checklist.md`) without adding a colliding architecture skill |
| 23 | `threejs/threejs-resources` | **KEEP** | Three.js object creation, disposal, GPU/render-target teardown |
| 24 | `threejs/threejs-performance` | **KEEP** | Three.js draw calls, instancing, LOD, culling, shadows, frame-loop cost |
| 25 | `threejs/react-three-fiber` | **KEEP** | R3F `Canvas`, `useFrame`, declarative scenes, React vs render loop |

*(Note: `REMOVE` = `0` whole existing skills removed; `spec-planning.md`, `ef-core/references/sql-and-migrations.md`, and `nodejs-runtime/references/observability.md` are removed/moved from old owners via `SPLIT`.)*

### B. Evaluated Candidate Capabilities (`7` Candidates + `WS-E5` Check)
| # | Candidate Capability | Verdict | Target Location & Resolution |
| --- | --- | --- | --- |
| 1 | `specification-engineering` (`WS-A`) | **NEW** (Skill #26) | `skills/engineering/specification-engineering/SKILL.md` (+ `references/spec-checklist.md`); absorbs WHAT/WHY from deleted `planning/references/spec-planning.md` §§1–3; supports spec-only requests without mandatory `spec.md` files |
| 2 | `database-engineering` (`WS-D` / `WS6`) | **NEW** (Skill #27) | `skills/backend/database-engineering/SKILL.md` (+ moved `references/sql-and-migrations.md` from `ef-core`); adds engine-neutral SQL, schema/indexes, zero-downtime migrations, pooling, and PITR/restore safety |
| 3 | `observability-reliability` (`WS-E1`) | **NEW** (Skill #28) | `skills/engineering/observability-reliability/SKILL.md`; breaks `csharp-async -> nodejs-runtime/references/observability.md` via delete+move and decouples outbound timeouts/retries/breakers/DLQ/outbox from `api-design` |
| 4 | `concurrency-safety` (`WS-E2`) | **NEW** (Skill #29) | `skills/engineering/concurrency-safety/SKILL.md`; cross-stack race conditions, TOCTOU, atomic CAS, and lock ordering; explicitly excludes C#/Node/React/SQL isolation owned by stack skills |
| 5 | `system-architecture` (`WS-C`) | **DEFER** (`REJECT NEW`) | `IMPROVE` `skills/architecture/simplest-correct/SKILL.md`; avoids failure-mode collision with `simplest-correct` and respects the `8,500 B` agent cap |
| 6 | `dependency-management` (`WS-E3`) | **REFERENCE** (`REJECT NEW`) | Shared `skills/engineering/refactoring/references/dependency-hygiene.md` (moved from `nodejs-runtime/references/threats.md`), linked from `refactoring`, `api-security`, `threats.md`, and `static-analysis.md` |
| 7 | `application-verification` (`WS-E4`) | **MERGE** / **IMPROVE** (`REJECT NEW`) | Merged into existing `verification` (+ `references/runtime-verification.md`) and `testing-strategy`; avoids trigger collision with `verification` |
| — | Codebase gardening (`WS-E5`) | **KEEP** (`0 B`) | Existing `refactoring` + `code-review/references/residue-checklist.md` + `workflows/references/static-analysis.md` |

## WS8 Decomposition Strategy Evaluation (7 Strategies)
| Strategy | Strength / Cost Profile | Verdict | Canonical Role in B3 |
| --- | --- | --- | --- |
| Vertical-slice | High cohesion, slice rollback, low integration cost | **ADAPT** | Default task slice for multi-feature `>=M` work (`planning/SKILL.md`, `decomposition-strategies.md`) |
| Behavior-driven | `M:N` scenario-to-AC/check coverage, isolates unmet scenarios | **ADAPT** | Scoping positive/negative/boundary ACs in `specification-engineering` (`spec-checklist.md`) |
| Contract-first | Brief upstream prereq unlocks wide low-coupling fan-out | **ADAPT** | Early shared type/schema prereq (`Consumes/Produces`, read-only consumers) |
| Module-based | Clean `files` ownership under disjoint packages/dirs | **KEEP** | Monorepo/multi-package refactors (`SHARED_DISJOINT_WRITES`) |
| Dependency-driven | Minimizes wait/rework via 3-way DAG without wave barriers | **KEEP** | Superior B3 baseline in `dispatch-naming.md` (`depends_on`, RW, integration constraint) |
| Risk-driven | Concentrates `detailed`/review budget on `HIGH`/`CRITICAL` | **KEEP / EXTEND** | Enforced even on `XS`/`S` `HIGH`/`CRITICAL` tasks (`F02`) |
| Verification-driven | Halts propagation early at unit gate; avoids proxy checks | **ADAPT** | Per-unit `verify-run` + `type-check != behavior` / non-lying check guard (`verification` + `runtime-verification.md`) |

## Full 14 Command × Skill × Activation Condition Matrix

All 14 canonical commands live in `commands/<name>.md` with symmetric wrappers in `adapters/command-skills/<name>/SKILL.md`, inheriting `workflows/references/dispatch-naming.md` and `workflows/references/clarification-gate.md`.

| # | Command (`commands/*.md`) | Core Skills Loaded | On-Demand / Domain Skills Loaded | Activation Condition & Stop/Scope Boundary |
| --- | --- | --- | --- | --- |
| 1 | `b3-plan` | `engineering/planning` (+ `references/decomposition-strategies.md`) | `engineering/specification-engineering` (`>=M` or `>=MEDIUM`-risk / spec-only WHAT+WHY), `architecture/simplest-correct` (system shape), matched stack/domain skills (`database-engineering`, `observability-reliability`, `concurrency-safety`, etc.) | Explicit planning request without coding; single-area inline vs `SHARED_READ_ONLY` scouts on multi-area; plan-only stop (no product edits) |
| 2 | `b3-implement` | `engineering/problem-solving`, `engineering/verification` | `engineering/specification-engineering` (`>=M` or `>=MEDIUM`-risk incl. `XS`/`S` `HIGH`/`CRITICAL` or unclear behavior; skipped on clear `XS`/`S`+`LOW`), smallest matched domain skill (`react-*`, `typescript-contracts`, `nodejs-runtime`, `api-design`, `api-security`, `database-engineering`, `csharp-async`, `aspnet-core`, `ef-core`, `observability-reliability`, `concurrency-safety`, `threejs-*`, `accessibility`), `testing-strategy`, `simplest-correct` | Specified change or existing plan; single-hop `Scope -> Plan -> Build -> Verify -> Review -> Fix -> Verify`; skips eager `feature-implementation.md` and skips spec/planning on trivial `XS`/`S`+`LOW` tasks; no auto-escalation to `/b3-review-loop` or `/b3-ship` |
| 3 | `b3-debug` | `engineering/debugging`, `engineering/verification` | `engineering/testing-strategy` (regression test), matched stack/cross-stack skill (`concurrency-safety`, `observability-reliability`, `database-engineering`, `nodejs-runtime`, `csharp-async`, `react-hooks`, etc.) | Bug, test failure, or broken invariant; root cause before patch + sibling sweep + `b3 guard verify-run`; escalates after 3 failed hypotheses |
| 4 | `b3-research` | *(None unconditionally)* | `engineering/research-engineering-patterns` (only when external adopt/reject/provenance contract fits) | Bounded code explanation, investigation, tech research, or option comparison; strictly read-only, no `.b3/research-ship/` state, stops when answered |
| 5 | `b3-audit` | `code-review/references/baseline-audit.md`, `references/review-template.md`, `engineering/code-review` | Matched domain/specialist lenses (`b3-{security,architecture,performance}-reviewer`, `api-security`, `database-engineering`, `observability-reliability`, `concurrency-safety`, `refactoring/references/dependency-hygiene.md`, `simplest-correct`) | Read-only baseline inspection of existing repo/subsystem/component (empty Git diff valid); allows read-only `verify-check`, forbids `verify-run`/receipts/edits |
| 6 | `b3-review` | `engineering/code-review` (`references/review-template.md`) | `references/github-pr-review.md` (PR read), `engineering/pr-feedback` (`--post` only), smallest matched domain/specialist skill (`concurrency-safety`, `database-engineering`, `observability-reliability`, `api-security`, `simplest-correct`, etc.) | Single-pass diff/branch/PR review (`diff-scope` + `mechanical-check` + `symbol-check` on refactors); never auto-fixes or starts `/b3-review-loop` |
| 7 | `b3-refactor` | `engineering/problem-solving`, `engineering/verification` | `engineering/refactoring` (+ `references/dependency-hygiene.md` on dep cleanup), `code-review/references/residue-checklist.md`, `engineering/performance-engineering` (default tech-neutral Optimize) or stack perf skill (`react-performance`, `nodejs-runtime`, `csharp-async`, `ef-core`, `database-engineering`, `api-design`, `threejs-*`) | Scoped Refactor, Cleanup, and/or measured Optimize subset only; preserves contracts & `INTENTIONAL COMPLEXITY`; labels unmeasured/noisy perf `INCONCLUSIVE`; stops without `/b3-ship` |
| 8 | `b3-verify` | `engineering/verification` (+ `references/runtime-verification.md` for live/app checks) | `workflows/references/static-analysis.md` (strategy/closure context) | Verify a named claim with executed evidence (`REUSE|LOCAL|BATCH|FULL` via `verify-run`/`verify-check`); outputs `PASS`, `FAIL`, or `UNKNOWN / INCOMPLETE` |
| 9 | `b3-review-loop` | `review-loop/strategy.md` (loads `engineering/code-review`, `engineering/verification`, `engineering/problem-solving` via `b3-reviewer` / `b3-fixer`) | Specialist reviewers (`b3-{security,architecture,performance}-reviewer`) + matched domain skills (`simplest-correct`, `api-security`, `database-engineering`, `concurrency-safety`, `observability-reliability`, etc.) | One-shot autonomous review-and-fix loop until gate, `STUCK`, or iteration cap; standalone `.b3/ship/review-loop/<slug>/` state; `SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL` |
| 10 | `b3-ship` | `workflows/ship.md` (`engineering/planning`, `engineering/specification-engineering`, `architecture/simplest-correct`, `engineering/problem-solving`, `engineering/verification`, `review-loop/strategy.md`) | `planning/references/decomposition-strategies.md`, `engineering/debugging`, `engineering/refactoring`, `engineering/testing-strategy`, `engineering/pr-feedback`, plus matched domain skills (`database-engineering`, `observability-reliability`, `concurrency-safety`, frontend/backend/threejs) | Autonomous delivery lifecycle (`Preflight -> Plan -> continuous Scope/Build/Verify/Review/Commit -> Finalize`), `resume`, or `status`; Markdown-only `ship.md`/`ship-templates.md` alignment (`active_tasks`, §2 `integration`, `Context Packet`) |
| 11 | `b3-research-ship` | `workflows/research-ship.md` (`engineering/research-engineering-patterns`, `engineering/verification`, `engineering/planning`, `engineering/specification-engineering`) | `engineering/problem-solving`, `engineering/code-review`, `review-loop/strategy.md`, `engineering/pr-feedback`, matched domain skills during optional implementation | Research-first autonomous delivery (`Preflight -> Research -> Verification -> Formalization -> [Impl/Review] -> Branch/PR -> Merge Policy`), `resume`, or `status`; `research-ship*` kept unchanged in WS-B |
| 12 | `b3-pr-resolve` | `engineering/pr-feedback`, `engineering/verification` | `engineering/debugging` / `engineering/problem-solving` + matched domain skill for confirmed thread root causes | End-to-end PR review thread handling (`resolve`); requires exact-commit `verify-check` + fix relevance before thread resolution; Parent owns `PR_MUTATION_OWNER_REQUIRED`; never auto-merges |
| 13 | `b3-pr-reply` | `engineering/pr-feedback` | *(Evidence/permalink context only; no code-edit skills)* | Reply to selected PR threads/comments (`fixed`, `already-fixed`, `disagreement`, `clarification`, `duplicate`, `blocked`, `--draft`); never edits code or resolves threads |
| 14 | `b3-pr-comment` | `engineering/pr-feedback` | `engineering/code-review` (existing verified review validation / delta-revalidation on moved `HEAD`) | Publish existing verified B3 review (`summary`, `inline`, `both`, `--draft`) with SHA freshness checks; posts `CONFIRMED` findings only; never auto-merges |

## Verification Honesty & Unverified Boundaries
- Static contract and YAML eval parity (`385 -> 409` fixtures, `43` `SKILL.md` frontmatters, and post-WS-G `always_on_total <= 15,777 B`) are executed in **Step 3** (`cargo test --test eval_contracts`).
- Live multi-host LLM activation across Cursor, Codex, Claude Code, and Antigravity and end-to-end token/cost-per-verified-result remain **`UNKNOWN / NOT_VERIFIED`** until live host benchmarking (`decision-005`).
