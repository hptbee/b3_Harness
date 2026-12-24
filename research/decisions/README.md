# Research decisions

Recommendations from research evidence and post-synthesis architectural evolution. Historical ADRs are retained intact; supersessions and amendments are noted in-place.

Each record: ADOPT / ADAPT / REJECT / DEFER with rationale and consequences.

| Decision | Topic |
| --- | --- |
| [decision-001-skill-core.md](decision-001-skill-core.md) | SKILL.md core |
| [decision-002-portability.md](decision-002-portability.md) | Portable core + adapters |
| [decision-003-progressive-disclosure.md](decision-003-progressive-disclosure.md) | Three-tier disclosure |
| [decision-004-review-loop.md](decision-004-review-loop.md) | Review loop v1 |
| [decision-005-evaluation.md](decision-005-evaluation.md) | Eval phased investment |
| [decision-006-frontend-skills.md](decision-006-frontend-skills.md) | Frontend domain skills |
| [decision-007-backend-skills.md](decision-007-backend-skills.md) | Backend domain skills |
| [decision-008-skill-synthesis.md](decision-008-skill-synthesis.md) | Skill mining synthesis |
| [decision-009-cursor-native-layout.md](decision-009-cursor-native-layout.md) | Cursor-native layout (**superseded by 013**) |
| [decision-010-autonomous-development.md](decision-010-autonomous-development.md) | One lifecycle workflow, no external runner (**amended/superseded in naming & waves by `/b3-ship` + 012/013/014 + PR #31 4-mode waves**) |
| [decision-011-product-repo-attach.md](decision-011-product-repo-attach.md) | Thin B3 pointer in product repos; no skill copy |
| [decision-012-autodev-v2-hardening.md](decision-012-autodev-v2-hardening.md) | Autodev v2: progressive disclosure, shift-left residue/risk checks, tiered review, deterministic guard |
| [decision-013-host-neutral-multi-host-layout.md](decision-013-host-neutral-multi-host-layout.md) | Host-neutral canonical core + symmetric 4-host adapters (supersedes 009) |
| [decision-014-autodev-parallel-waves-and-mechanical-pass.md](decision-014-autodev-parallel-waves-and-mechanical-pass.md) | Parallel disjoint waves, `impl_agent` cache resume, CLI mechanical pass, bug-class sweep, 2-tier circuit breaker |
| [decision-015-evidence-gates-tripwires-and-context-budgets.md](decision-015-evidence-gates-tripwires-and-context-budgets.md) | Evidence-backed verification receipts, deterministic tripwires, symbol ledger, rw wave/worktree safety, and 4-tier routing |
| [decision-015-native-guard-event-hooks.md](decision-015-native-guard-event-hooks.md) | Native event-driven guard hooks (`b3 hook`) across Git and supported hosts with fail-closed policy boundaries |
| [decision-016-standalone-commands-quality-and-context.md](decision-016-standalone-commands-quality-and-context.md) | Hardened standalone command verification provenance, risk-adaptive planning/review, debug invariant sweeps, standalone review-loop state, and single-hop command loading |
| [decision-017-global-cursor-integration.md](decision-017-global-cursor-integration.md) | Machine-wide Cursor (`~/.cursor/`) and Antigravity (`~/.gemini/config/plugins/b3-ai-engineering/`) global installers, unified `adapters/install-global.{ps1,sh}` dispatcher, manifest verification, and coexistence rules |
| [decision-018-research-ship-workflow.md](decision-018-research-ship-workflow.md) | Portable `/b3-research-ship` workflow, `evidence-check`, provider-neutral `merge-policy-check` (**amended**: native provider rulesets/protection decoupled from `b3-guard` Core + optional thin `b3-github-verify`, sanitized pilot notes in [../validation/research-ship-pilot-notes.md](../validation/research-ship-pilot-notes.md)) |
| [decision-019-full-system-skill-synthesis.md](decision-019-full-system-skill-synthesis.md) | Full-system skill synthesis (WS1–WS9 + WS-G portfolio reassessment): `performance-engineering` + 4 canonical skills (`specification-engineering`, `database-engineering`, `observability-reliability`, `concurrency-safety`; `24 -> 29`), on-demand references, WS8/WS-B decomposition & lifecycle hardening, and frontmatter tightening |
| [decision-020-v2-1-intelligent-minimalism.md](decision-020-v2-1-intelligent-minimalism.md) | v2.1 Intelligent Minimalism: canonical skill portfolio standard (`docs/skill-standard.md`), evidence-gated domain skill consolidation (`29 -> 25` canonical skills: `react-hooks` into `react-components`, `aspnet-core`+`csharp-async` into `dotnet-backend`, `threejs/*` into `threejs`), command/workflow/agent alignment, and fail-closed flat-index stale-junction verification |
| [decision-021-v2-4-runtime-portability-defer.md](decision-021-v2-4-runtime-portability-defer.md) | Runtime Portability & Execution Control — T001 entry-gate **DEFER** decision (preserved without arbitrary future version assignment; conditional Phase 6) |
| [decision-022-v2-4-adaptive-context-intelligence.md](decision-022-v2-4-adaptive-context-intelligence.md) | v2.4 Adaptive Execution & Context Intelligence: repository-wide capability/gap audit, hierarchical context discovery (`b3 context resolve`), adaptive verification optimization (`diff-scope` scope recommendation + `verify-run --reuse-from auto`), live-first navigation, noise reduction, adaptive exploration, and Controlled Learning Loop DEFER decision |
| [decision-023-v2-9-1-implementation-quality-and-planner.md](decision-023-v2-9-1-implementation-quality-and-planner.md) | v2.9.1 Implementation Quality, Adaptive Planning & Defect Prevention: capability/gap analysis, 11-source selective research decisions, dedicated read-only `b3-planner` (`spec-only`/`plan-only`/`spec+plan`), deterministic plan/readiness checks, adaptive test-first & test effectiveness, and pre-review implementation convergence |
| [decision-024-v2-9-2-implementation-quality-before-review.md](decision-024-v2-9-2-implementation-quality-before-review.md) | v2.9.2 Implementation Quality Before Review: one shared Build method (`build-method.md`), discriminating tests, portable structured required-case proof (`src/guard/test_proof.rs` + Node native runner pilot), 3-stage UI/SQLite replays, 12-task `A/B/C` paired pilot, and `b3-implementer` (Arm C) DEFER decision |
| [decision-025-v2-9-2-domain-skill-effectiveness.md](decision-025-v2-9-2-domain-skill-effectiveness.md) | v2.9.2 PR B Domain Skill Effectiveness & Optimization: 12-repository + `arXiv:2602.12670` research dispositions, zero-always-on-growth domain skill upgrades (`react-components`, `react-performance`, `typescript-contracts`, `accessibility`, `nodejs-runtime`, `api-design`, `threejs`), 3 focused on-demand references, and activation/behavioral evaluation boundaries |
