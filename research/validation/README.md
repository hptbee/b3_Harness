# Real-world validation & pilot provenance

> **Historical framing:** Individual validation records (`v1`–`v3`, `codex-host-v1`, `research-ship-pilot-notes.md`) preserve point-in-time evidence and boundary validations without rewriting past runs. Current canonical layout uses host-neutral root directories per [../decisions/decision-013-host-neutral-multi-host-layout.md](../decisions/decision-013-host-neutral-multi-host-layout.md) (`25` canonical skills + `14` command-skills = `39` `SKILL.md` files, `14` commands; live YAML eval fixture inventory in [`../../evals/README.md`](../../evals/README.md)).

**Initial date:** 2026-09-07  
**Branch:** `cursor/real-world-validation-v1-a097`  
**Method:** description-driven activation (this agent, B3 loaded) + tabletop application of skills to realistic snippets + manual review-loop and lifecycle walkthroughs.

v1 was **not** a live host-loader experiment. v2: Cursor **discovers** the initial 23 project skills in Customize → Skills after a local `.cursor/skills` junction (`cursor-host-v2.md`). v3: skills/commands/agents/rules lived on committed Cursor discovery paths (`cursor-host-v3.md`, later superseded by host-neutral root + `sync-skills` (later replaced by `b3 sync`) in decision-013). Live UI auto-activation across hosts remains `NOT VERIFIED`.

| File | Contents |
| --- | --- |
| [validation-matrix.md](validation-matrix.md) | Tasks V1–V25 |
| [activation-results.md](activation-results.md) | v1 pre-retune description judge |
| [activation-results-v2.md](activation-results-v2.md) | v2 post-retune description judge (not host loader) |
| [cursor-host-v2.md](cursor-host-v2.md) | Cursor discovery: baseline FAIL; project Skills UI **PASS** (23 initial skills) after `.cursor/skills` junction |
| [cursor-host-v3.md](cursor-host-v3.md) | Historical layout after decision-009 (superseded by decision-013); UI auto-activation **NOT VERIFIED** |
| [codex-host-v1.md](codex-host-v1.md) | Historical Codex host discovery & command-routing validation notes |
| [antigravity-host-v1.md](antigravity-host-v1.md) | Targeted Antigravity `/b3-ship` acceptance, env probe & continuous overlap traces (`v2.2`–`v2.3`) |
| [v2-4-adaptive-context-eval.md](v2-4-adaptive-context-eval.md) | v2.4 Adaptive Execution & Context Intelligence: before/after CLI comparison, 8-scenario corpus & 4-host status matrix |
| [v2-9-1-implementation-quality.md](v2-9-1-implementation-quality.md) | v2.9.1 Implementation Quality, Adaptive Planning & Defect Prevention validation & regression record |
| [v2-9-2-domain-skill-effectiveness.md](v2-9-2-domain-skill-effectiveness.md) | v2.9.2 PR B Domain Skill Effectiveness & Optimization: D0 vs D1 context/activation/defect-discriminator audit & D2/D3 protocol |
| [v2-9-4-antigravity-pilot-results.md](v2-9-4-antigravity-pilot-results.md) | v2.9.4 Antigravity six-run implementation pilot: hidden task passes Native 2/3 vs B3 3/3 pre-review; lifecycle incomplete and cost unknown |
| [research-ship-pilot-notes.md](research-ship-pilot-notes.md) | Sanitized historical `/b3-research-ship` external-pilot boundary & governance validation notes (relocated from `docs/research-ship-tuvi-pilot.md`) |
| [composition-results.md](composition-results.md) | Multi-skill stacks |
| [review-loop-results.md](review-loop-results.md) | Four manual loops + two agents (**tabletop v1**; current procedure is `review-loop/strategy.md`) |
| [portability-results.md](portability-results.md) | Cursor / Codex / Claude |
| [failures.md](failures.md) | Observed production-like failures |
| [decisions.md](decisions.md) | ADOPT / ADAPT / REJECT / DEFER |
| [scorecard.md](scorecard.md) | Per-skill scorecard |
| [provenance-note.md](provenance-note.md) | Licensing INCOMPLETE; profiles unfilled |
| [v2-9-6-wave0-audit.md](v2-9-6-wave0-audit.md) | Independent frozen-baseline audit and finding register |
| [v2-9-6-quality-evaluation.md](v2-9-6-quality-evaluation.md) | Historical taxonomy, pilot method and metric contract |
| [v2-9-6-maintainability-hosts.md](v2-9-6-maintainability-hosts.md) | Hotspot, context and host evidence inventory |
| [v2-9-6-master-plan.md](v2-9-6-master-plan.md) | Campaign tasks, evidence gates, dependencies and release preparation |
| [v2-9-6-wave0-validation.md](v2-9-6-wave0-validation.md) | Independent cross-review and verification record |
| [v2-9-6-wave1-pilot-preflight.md](v2-9-6-wave1-pilot-preflight.md) | T002 pilot preflight and isolation constraints |
| [v2-9-6-initial-quality.md](v2-9-6-initial-quality.md) | T006 implementation quality and development evidence |
| [v2-9-6-maintenance-evidence.md](v2-9-6-maintenance-evidence.md) | T008 maintainability comparisons for C06 and C07 |
| [v2-9-6-host-evidence.md](v2-9-6-host-evidence.md) | T009 risk, merge authorization and Windows host checks |
| [v2-9-6-cache-evidence.md](v2-9-6-cache-evidence.md) | T010 cache reproduction and evidence for deferring the optimization |
| [v2-9-6-pilot-results.md](v2-9-6-pilot-results.md) | T011 public reviewer comparison and blocked blind trial |
| [v2-9-6-release-readiness.md](v2-9-6-release-readiness.md) | T013 pre-release checklist. See the [changelog](../../CHANGELOG.md) for the release outcome. |
| [v2-9-7-master-plan.md](v2-9-7-master-plan.md) | Historical Master Plan v17: daily workflows, recurrence prevention, public control and integrated release checks; release disposition in [PR #178](https://github.com/hptbee/b3_Harness/pull/178). |
| [v2-9-7-baseline.md](v2-9-7-baseline.md) | T001 frozen baseline and public controls |
| [v2-9-7-t002-navigation.md](v2-9-7-t002-navigation.md) | T002 code navigation |
| [v2-9-7-t003-impact.md](v2-9-7-t003-impact.md) | T003 change impact and test selection |
| [v2-9-7-t004-hygiene.md](v2-9-7-t004-hygiene.md) | T004 diff hygiene |
| [v2-9-7-t005-delta.md](v2-9-7-t005-delta.md) | T005 delta review, affected callers and ledger freshness |
| [v2-9-7-t006-diagnostics.md](v2-9-7-t006-diagnostics.md) | T006 verification diagnostics and receipt freshness |
| [v2-9-7-vitest-evidence.md](v2-9-7-vitest-evidence.md) | T007 optional Vitest adapter experiment |
| [v2-9-7-packet-portability.md](v2-9-7-packet-portability.md) | T008 Windows resume-packet fixture portability |
| [v2-9-7-regression-replay.md](v2-9-7-regression-replay.md) | T009 regression replay and root/sibling disposition |
| [v2-9-7-integrated-audit.md](v2-9-7-integrated-audit.md) | T010 integrated cross-layer audit and public controls |
| [v2-9-7-field-results.md](v2-9-7-field-results.md) | T011 field controls, host/platform evidence and limitations |
| [v2-9-7-extension-pilot-prereg.md](v2-9-7-extension-pilot-prereg.md) | T021 frozen preregistration and public comparator |
| [v2-9-7-t014-first-pass.md](v2-9-7-t014-first-pass.md) | T014 intent-first routing and bounded counterexample controls |
| [v2-9-7-t015-impact-closure.md](v2-9-7-t015-impact-closure.md) | T015 lexical symbol coverage and consumer-closure guidance |
| [v2-9-7-t016-root-siblings.md](v2-9-7-t016-root-siblings.md) | T016 semantic sibling disposition and historical evidence |
| [v2-9-7-t017-consolidation.md](v2-9-7-t017-consolidation.md) | T017 frozen reviewer cohort and dependency-ordered consolidation |
| [v2-9-7-t018-preservation.md](v2-9-7-t018-preservation.md) | T018 applicable witness binding and native proof controls |
| [v2-9-7-t019-adversarial.md](v2-9-7-t019-adversarial.md) | T019 bounded material-risk counterexample review |
| [v2-9-7-extension-pilot-results.md](v2-9-7-extension-pilot-results.md) | T020 paired public comparison, nonblind proxy and limitations |
| [v2-9-7-t022-capacity-amendment.md](v2-9-7-t022-capacity-amendment.md) | T022 historical capacity proposal and owner-revised Adaptive Review Budget evidence. |
| [v2-9-7-t023-platform-policy.md](v2-9-7-t023-platform-policy.md) | T023 conditional platform policy, deterministic controls and provisional applicability. |
| [v2-9-7-release-readiness.md](v2-9-7-release-readiness.md) | Historical T013 prevalidation checklist; final exact-candidate and post-release evidence in [PR #178](https://github.com/hptbee/b3_Harness/pull/178) and [v2.9.7 changelog](../../CHANGELOG.md#297---root-cause--recurrence-prevention-2026-12-29). |
| [v2-9-8-master-plan.md](v2-9-8-master-plan.md) | Reliability & Correctness Hotfix; T001–T009, F01–F04. |
| [v2-9-9-master-plan.md](v2-9-9-master-plan.md) | Execution Efficiency & Token Optimization: 28 tasks, P0 test time and ledger continuity, measured evidence and final Draft PR. |
| [v2-9-9-t001-baseline-identity.md](v2-9-9-t001-baseline-identity.md) | Exact published v2.9.8 and isolated v2.9.9 baseline identity. |
| [v2-9-9-t002-execution-baseline.md](v2-9-9-t002-execution-baseline.md) | Historical measured execution baseline and daily evaluation protocol. |
| [OBS-01 and OBS-02 from PR #148](v2-9-9-review-observations.md) | LOW investigations moved to [v2.9.10](../../docs/roadmap.md#v2910--harness-self-evaluation--workflow-quality). The filename preserves the original assignment. |
| [v2-9-11-master-plan.md](v2-9-11-master-plan.md) | v2.9.11 plan v2, 23 tasks; scope frozen for handover. |
| [v2-9-11-handover.md](v2-9-11-handover.md) | Antigravity checkpoint: actual Wave 1 baseline, custody, task dispositions and next steps. |
| [Ledger](v2-9-11-ledger-baseline.md), [verification](v2-9-11-verification-baseline.md), [reconciliation](v2-9-11-reconciliation-baseline.md), [DX](v2-9-11-dx-baseline.md), [freeze draft](v2-9-11-baseline-measurements.md) | Preserved characterization; no final T006 freeze, production change or v2.9.11 readiness claim. |

## What was not done

- Automated LLM eval runner (still deferred)
- New domain skills beyond the synthesized catalog (no Dapper skill; `pr-feedback` added in engineering catalog via PR #32)
- Inferring Tùng’s preferences into `profiles/tung/` (remained uncreated)
- Live UI host subagent isolation proof across all 4 hosts (still `NOT VERIFIED`)

## Minimal Outcome Feedback Template

For targeted real-host checks, correlate existing run/review artifacts without adding a telemetry daemon:

| Host & Version | Revision | Requested vs Actual Model/Mode | Static/Native vs Live Scope | Outcome & Causal Evidence |
| --- | --- | --- | --- | --- |
| `<host> (<ver\|UNKNOWN>)` | `<sha>` | `requested=<m> actual=<m\|UNKNOWN>` | `<native\|directly_observed\|NOT_VERIFIED>` | `<PASS\|FAIL\|INCOMPLETE + receipt/ledger>` |
