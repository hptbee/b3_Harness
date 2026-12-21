# B3 Harness v2.9.1 — Implementation Quality Validation & Regression Record

- **Branch / Worktree:** `feat/v2.9.1-implementation-quality` (`D:/Project/b3_Harness_v291`, isolated linked worktree)
- **Base Commit (`origin/main`):** `d37eb90b67be4f317bb745d3efcf6523d652840d`
- **Dedicated Run ID:** `20261221-0108-v291-implementation-quality`
- **Scope Boundary:** No edits to `D:/Project/b3_Harness`, concurrent `feat/v2.9-review-effectiveness`, `PR #102` exclusive modules, `Cargo.toml` version/dependencies, or `.github/workflows/*`.

## 1. Static Context & Overhead Assessment (`b3 context measure --strict`)

| Metric | Baseline (`origin/main` `d37eb90b`) | Candidate (`v2.9.1`) | Delta |
| --- | ---: | ---: | ---: |
| `always_on_total` (LF bytes) | `13,658 B` | `13,636 B` | `-22 B` (`0` growth) |
| `AGENTS.md` | `2,555 B` | `2,533 B` | `-22 B` |
| `rules/*.md` | `5,115 B` | `5,115 B` | `0 B` |
| Skill frontmatters (`39` skills) | `5,988 B` | `5,988 B` | `0 B` |
| `agents_roles_total` (`6` roles) | `8,390 B` (5 roles) | `10,243 B` (6 roles, cap `10,800 B`) | `+1,853 B` (on-demand only; incl. Claude `tools: Read, Glob, Grep`) |
| `max_skill_file` | `<= 4,000 B` | `<= 4,000 B` | `PASS` |
| `warnings` | `0` | `0` | `0` |

- **`XS`/`S` `LOW` fast path preserved:** `0` extra planner dispatches, `0` mandatory spec files, `0` pre-mortem overhead, and `0 B` added to `always_on_total`.
- **Runtime token usage:** `UNKNOWN / NOT_VERIFIED` (offline Windows environment; static byte counts only).

## 2. Regression Coverage Matrix (Scenarios `1..44` + Product-Repo Cases)

All new integration tests live inside the 13 existing CI-sharded test binaries (no new `tests/*.rs` binary, honoring Section 26's `.github/workflows/*` freeze).

| Scenarios | Group / Behavior | Executable Proof / Fixture |
| --- | --- | --- |
| `1, 7` | Evidence-resolved ambiguity & valid plan reuse (`invalidated=0`) | `tests/plan_intelligence.rs::v291_g1_planning_and_requirement_quality_scenarios_01_to_10`; `evals/agents/b3-planner/should-not-trigger/valid-existing-plan-reuse.yaml` |
| `2, 3, 4` | Material ambiguity placeholder, conflicting edge, missing `REQ` | `v291_g1_*`, `v291_plan_traceability_placeholders_and_contract_edges` (`MISSING_FIELD`, `INCOMPATIBLE_CONTRACT_EDGE`, `UNMAPPED_REQUIREMENT`) |
| `5, 6` | Goal-backward unwired feature & missing producer/consumer | `v291_g1_*` (`MISSING_CONSUMER`, `MISSING_PRODUCER`); `evals/workflows/ship/v291-goal-backward-unwired-feature-rejected.yaml` |
| `8, 9, 10` | Stale plan selective replan, small `HIGH`/`CRITICAL` promotion, `XS`/`S` `LOW` fast path | `v291_g1_*` (`invalidated\|T001,T002`, `risk=HIGH/CRITICAL`, `tier=XS` + `risk=LOW`); `evals/agents/b3-planner/should-not-trigger/clear-xs-low-risk-inline-fix.yaml` |
| `11, 12, 20` | Shared contract change, sibling path parity, cross-task integration | `v291_g2_implementation_correctness_and_product_scenarios_11_to_20` (cross-stack `OrderDto` plan); `evals/workflows/ship/v291-product-repo-cross-stack-defect-prevention.yaml` |
| `13, 14, 15, 16, 17` | Partial failure rollback, retry idempotency, cleanup, state transition guard, positive control | `v291_g2_*` (`process_order` **illustrative model**, not a `b3` runtime command); `evals/workflows/ship/v291-correct-by-design-state-retry-and-cleanup.yaml` |
| `18, 19` | Unauthorized `UNREQUESTED` scope & unwired helper symbol | `v291_g2_*` (`mechanical-check` exit `2`, `symbol-check` flags `unused_validator`); `evals/workflows/ship/v291-pre-review-convergence-gap-classification.yaml` |
| `21, 22, 23, 24` | Ineffective assertion, mirrored production logic, condition inversion, RED->GREEN | `v291_g3_test_effectiveness_sensitivity_and_property_boundaries_21_to_27` (**illustrative unit model**); `evals/workflows/ship/v291-test-effectiveness-and-sensitivity.yaml` |
| `25` | Seeded property-based boundary generator (0 extra deps) | `v291_g3_*` (`seed = 0xB3_2910`, `64` generated plan DAGs via `b3::guard::plan::{parse_plan_markdown, validate_plan, compute_graph}`) |
| `26, 27` | Missing optional tool honesty (`UNKNOWN / INCOMPLETE`) & clean-tree receipt reuse | `v291_g3_*` (`VERIFY_REUSED` via `b3 guard verify-run` + illustrative unavailable-tool fallback assertion) |
| `28, 29, 30, 31, 34, 35` | Dedicated `b3-planner` activation, inline path, plan reuse, Parent authority, honest missing capability, host command-skill reachability | `tests/config_and_routing.rs::v291_b3_planner_aliases_to_planning_and_checks_materialized_pins`, `tests/adapters_and_hosts.rs::v291_b3_planner_materializes_readonly_across_host_adapters`, `tests/eval_contracts.rs::v291_planner_convergence_and_host_reachability_contracts`, `evals/agents/b3-planner/**`, `evals/workflows/ship/v291-adaptive-planner-routing-and-parent-authority.yaml` |
| `32, 33, 42` | Conflicting write ownership serialization & `A -> B -> C` invalidation preserving `D` | `v291_g4_planner_orchestration_and_historical_b3_scenarios_28_to_44` (`check-wave --partition`, `unaffected=D`) |
| `36, 37, 38, 39, 40, 41, 43, 44` | Same task ID across runs, cross-namespace isolation, valid reuse vs stale fallback, producer change revocation, unrelated change preservation | `v291_g4_*` (`ship` vs `research-ship` markers, stale `--reuse-from` fresh exec, `SCOPE_MODIFIED_AFTER_COMMIT`, `valid_completed=A`), plus real multi-worktree guard CLI isolation test `tests/plan_intelligence.rs::pr104_cross_run_and_cross_namespace_guard_isolation` (`new-run`, `resolve-run`, `verify-run`, `run-check`, `list-runs`) |
| Readiness | Invalid readiness token, stale `plan_version`, unsupported `ready`, draft `completed` | `tests/plan_intelligence.rs::v291_run_check_rejects_invalid_draft_stale_and_unsupported_readiness`; `tests/run_intelligence.rs::pr104_research_ready_uses_the_documented_units_table`, `pr104_research_ready_stage_and_source_controls`, `pr104_replan_retains_proven_active_worker_with_ready_approach`, `pr104_replan_active_worker_negative_controls` |

**Representative product-repository coverage:** frontend/backend integration (`OrderDto` + `OrderCard.tsx`), API response contracts, business-rule combinations (single-variable isolation + pairwise rules in `spec-checklist.md` & `test-quality.md`), DB atomic rollback & retry idempotency, config/env host adapter differences, UI state rendering (`loading`/`empty`/`error`/`success`), and refactoring consumer-contract preservation (`refactoring/SKILL.md` + `symbol-check`).

## 3. Observation-Boundary (`A / B / C`) Quality Metrics & Reproducible Protocol

| Boundary | Candidate Identity | What Is Recorded |
| --- | --- | --- |
| **A (Pre-review)** | `HEAD` + tree hash before `b3-reviewer` starts | Convergence-caught gaps (`MISSING/PARTIAL/CONTRADICTS/UNREQUESTED/UNVERIFIED`), escaped pre-review defects, `HIGH/CRITICAL` defects, requirement/edge/integration omissions, planner/worker dispatch counts, verify reuse |
| **B (Post-internal-review)** | `HEAD` after internal review + remediation | Review/remediation rounds, fix-induced regressions, review/fix tokens (if host emits telemetry; else `UNKNOWN`) |
| **C (Final independent grading)** | Final candidate SHA vs hidden grading checks | First-pass acceptance, final confirmed defects, total delivery tokens (`UNKNOWN` when unmeasured), elapsed time |

- **Deterministic harness unit test (synthetic only):** `tests/plan_intelligence.rs::v291_g5_observation_boundaries_abc_and_quality_metrics_benchmark` is a **synthetic** 8-row schema/denominator calculator check validating math and `None -> UNKNOWN` honesty (never coercing unobserved tokens to `0`). It is **not** measured production defect-reduction data.
- **Reproducible `A / B / C / D` live comparison protocol (when live LLM runs are available):**
  1. Prepare isolated clones of the same fixture corpus for `(A) origin/main`, `(B) v2.9`, `(C) v2.9.1`, and `(D) v2.9 + v2.9.1` with identical starting commits, checks, model routing, and task budgets.
  2. Keep grading checks strictly outside candidate workspaces.
  3. Record candidate commit/tree identity and observations at Boundaries `A`, `B`, and `C` without exposing grading answers to implementers.
  4. Report `n`, variance, environment, and any unobserved metric as `UNKNOWN / NOT_VERIFIED`.
- **Aspirational benchmark targets vs current measured status:** Live multi-run LLM defect-reduction targets (`>=50%` pre-review defect drop, `>=70%` `HIGH/CRITICAL` drop, `>=85%` first-pass acceptance, `>=70%` req omissions drop, `>=60%` missed edge cases drop, `>=40%` review/fix token drop, `>=30%` total token drop) are **NOT_VERIFIED / UNKNOWN** in this offline execution. No simulated defect counts or fabricated percentages are claimed.

## 4. Verification, Isolated Multi-Host Smoke & Concurrent Integration Status

### 4.1 Full Verification Suite & Release Build (Post-`F01–F06` Remediation)

- **PR #104 review (`31eb807`) `F01–F06` RED → GREEN proof:** Applied `PR104-31eb807-regressions.patch` before any production edits:
  - Pre-fix (RED): `8/8` failed (`run_intelligence pr104_` `0/2`; `plan_intelligence pr104_` `0/5`; `adapters_and_hosts v291_b3_planner_materializes_readonly_across_host_adapters` `0/1`).
  - Post-fix (GREEN): `8/8` passed, plus sibling/negative controls (`pr104_research_ready_stage_and_source_controls`, `pr104_replan_active_worker_negative_controls` including pending-task `plan_version` mismatch, `pr104_sibling_controls_and_freeform_compat`, `pr104_cross_run_and_cross_namespace_guard_isolation`, and `b3 sync --host claude` + forbidden write/shell/task tool checks).
- **Test count reconciliation (`31eb807` `553` vs `573`):** Programmatic re-sum of the `31eb807` test log yields `184` unit + `389` integration = **`573` passed, `0` failed**; the previously written `553` was a manual addition typo (no missing or failed tests).
- `cargo fmt --all -- --check`: **PASS** (`FMT_OK`, exit `0`).
- `cargo clippy --all-targets -- -D warnings`: **PASS** (`CLIPPY_OK`, exit `0`, `0` warnings).
- `cargo test` (parsed programmatically from executed log): **PASS** (`584` passed, `0` failed, `0` ignored):
  - Unit tests (`src/lib.rs`): `184 passed` (`src/main.rs`: `0`; doc-tests: `0`).
  - Integration binaries (all `13` existing CI-sharded targets): `adapters_and_hosts` `35`, `bootstrap_lifecycle` `14`, `config_and_routing` `26`, `eval_contracts` `23`, `guard_security_and_behavior` `42`, `hook_integration` `25`, `merge_policy_security` `28`, `native_core_behaviors` `33`, `plan_intelligence` `22`, `pr_feedback_lifecycle` `29`, `review_convergence_acceptance` `28`, `run_intelligence` `77`, `state_home_worktrees` `18`.
- `cargo build --release`: **PASS** (`RELEASE_OK`, exit `0`, `2m 02s`).
- `target/release/b3.exe context measure --strict`: **PASS** (`CONTEXT_OK`, exit `0`, `always_on_total = 13,636 B`, `agents_roles_total = 10,243 B`, `max_skill_file = 3,931 B`, `warnings = 0`).

### 4.2 Isolated Temp-Dir Multi-Host Smoke Verification

Executed strictly inside disposable `$env:TEMP` roots (never touching user `~/.cursor`, `~/.gemini`, or `~/.b3/config.toml`; cleaned up after run):
- `b3 install global install|verify --host all`: **PASS** (`cursor` `skills=25 commands=14 agents=6`, `b3-planner.md` has `readonly: true`; `antigravity` `skills=39 agents=6 rules_bytes=5585`, `b3-planner.md` frontmatter has `tools: [read_file]` with no write tools).
- `b3 install product --host cursor|codex|claude|antigravity`: **PASS** (all 4 hosts exit `0`).
- `b3 sync` + `b3 sync --verify-only` in 4 separate clones: **PASS** (all 4 hosts exit `0`; Cursor exposes `readonly: true`, Claude exposes `tools: Read, Glob, Grep` + `readonly: true`, Codex links 39 flattened skills, Antigravity writes `.agents/skills.json` with 39 visible `SKILL.md` entries).

### 4.3 Concurrent 3-Way Integration Check (`PR #102` + `PR #103` + `PR #104`)

Refreshed `origin/main` = `d37eb90b67be4f317bb745d3efcf6523d652840d` (no drift). Open PRs: `PR #102` (`origin/fix/v2.9-orchestration-and-evidence-ownership` @ `7833e7bb308762d4d764e32230dce8e7e2b117d8`), `PR #103` (`origin/feat/v2.9-review-effectiveness` @ `9b6e80227144ddf48c0850dcbdb51ae993e38547`), `PR #104` (`feat/v2.9.1-implementation-quality`), and draft `PR #82`.

Executed inside a disposable detached worktree (`%TEMP%\b3-pr104-3way`, removed cleanly afterward; never merged into `feat/v2.9.1-implementation-quality`):
- **Merge mechanics:** `PR #102` fast-forwarded cleanly; `PR #103` merged cleanly; applying `PR #104` via `git apply --3way` merged **all Rust/code files** (`src/guard/plan.rs`, `src/guard/runs.rs`, `tests/run_intelligence.rs`, `tests/plan_intelligence.rs`, `tests/adapters_and_hosts.rs`, `tests/config_and_routing.rs`) with **0 conflicts** and surfaced the **7 expected prose/test conflicts**: `docs/evaluation.md`, `evals/README.md` (`436` combined fixtures), `skills/engineering/problem-solving/SKILL.md` (`3,494 B` LF), `tests/eval_contracts.rs`, `workflows/feature-implementation.md`, `workflows/research-ship.md`, `workflows/ship.md`.
- **Context budget:** Initial union produced 2 warnings (`workflows/ship.md` `9,812 B > 9,500 B`, `workflows/research-ship.md` `9,559 B > 9,500 B`); tightening wording in the disposable worktree achieved **`exit 0`, `warnings: 0`, `always_on_total = 13,636 B`, `max_skill_file = 3,931 B`**.
- **Executed test results in 3-way worktree:**
  - `adapters_and_hosts`: **`35/35` PASS**
  - `config_and_routing`: **`26/26` PASS**
  - `review_convergence_acceptance` (`v2.9`): **`36/36` PASS**
  - `run_intelligence` (`PR #102` + `PR #103` + `PR #104`): **`87/87` PASS**
  - Unit tests (`--lib`): `186/187` PASS (`guard::cache::tests::v27_cache_tracks_instructions_manifests_worktree_legacy_and_selective_reuse` failed only due to pre-existing host directory `%TEMP%\wt2-v27-cache` already existing from an earlier unrelated run; `184/184` passed on PR #104 standalone).
  - `eval_contracts`: `19/24` PASS (`5` literal-phrase assertions tripped by the `9,500 B` prose trim in `workflows/ship.md` and `skills/engineering/problem-solving/SKILL.md` — straightforward rebase edits when landing after `PR #103`).
  - `plan_intelligence`: `21/22` PASS (`pr104_cross_run_and_cross_namespace_guard_isolation` returned exit `2` `RUN_ATTENTION` with `valid_completed=T001`, `stale_or_unproven=none`, and `review-candidate:CANDIDATE_CHANGED_AFTER_REVIEW` — confirming `PR #103`'s new `v2.9` review-evidence gate stays fail-closed on runs lacking a review ledger; update that test fixture during post-`PR #103` rebase).

**6-axis semantic compatibility assessment (`v2.9.1` vs `PR #103` / `v2.9`):**
1. **Planning vs review requirements:** Disjoint — `v2.9.1` owns `Preflight`/`Spec`/`Plan`/`b3-planner`; `v2.9` owns review perspectives/convergence.
2. **Implementation convergence vs independent review:** Explicit handoff — convergence is implementer-side pre-review only and never substitutes for `v2.9` independent review.
3. **Verification contracts vs review evidence:** Clean — `v2.9.1` preserves `verify-run`, `verify-check`, and `review-ledger` semantics untouched.
4. **Readiness vs completion semantics:** Orthogonal — `v2.9.1` tightens `readiness` in `runs.rs` without altering `v2.9` review PASS verdicts.
5. **Agent registration & dispatch:** Additive — `b3-planner` (`planning` route) adds the 6th role without altering `b3-reviewer`, `b3-fixer`, or specialist roles.
6. **Context & execution overhead:** Post-merge rebase MUST re-check `skills/engineering/problem-solving/SKILL.md <= 4,000 B` and `b3 context measure --strict` (`always_on_total <= 13,658 B`, `warnings = 0`).

**Recommended merge order:** `PR #102` → `PR #103` (`v2.9`) → `v2.9.1` (rebase the 7 conflict files onto `main`, preserving both sides' contracts and re-running `cargo test` + `b3 context measure --strict`).

## 5. Honest Limitations

- **Linux / macOS CI:** Not executed locally on Windows; awaits GitHub Actions CI after PR creation.
- **Live IDE / Cloud Host UI Discovery:** Tested via isolated temp-dir `b3 install` / `b3 sync` materialization only; live Cursor/Codex/Claude Code/Antigravity UI sessions are `NOT_VERIFIED`.
- **Live LLM `A / B / C / D` Metrics & Token Telemetry:** `UNKNOWN / NOT_VERIFIED` (requires live billed multi-run execution).
- **Optional External Mutation/Property Tools (`cargo-mutants`, `proptest`):** Guided on demand with honest `UNKNOWN / INCOMPLETE` fallback when absent; zero mandatory Cargo dependencies added.
