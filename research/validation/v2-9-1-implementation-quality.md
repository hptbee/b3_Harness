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
| `agents_roles_total` (`6` roles) | `8,390 B` (5 roles) | `10,192 B` (6 roles, cap `10,200 B`) | `+1,802 B` (on-demand only) |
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
| `13, 14, 15, 16, 17` | Partial failure rollback, retry idempotency, cleanup, state transition guard, positive control | `v291_g2_*` (`process_order` model); `evals/workflows/ship/v291-correct-by-design-state-retry-and-cleanup.yaml` |
| `18, 19` | Unauthorized `UNREQUESTED` scope & unwired helper symbol | `v291_g2_*` (`mechanical-check` exit `2`, `symbol-check` flags `unused_validator`); `evals/workflows/ship/v291-pre-review-convergence-gap-classification.yaml` |
| `21, 22, 23, 24` | Ineffective assertion, mirrored production logic, condition inversion, RED->GREEN | `v291_g3_test_effectiveness_sensitivity_and_property_boundaries_21_to_27`; `evals/workflows/ship/v291-test-effectiveness-and-sensitivity.yaml` |
| `25` | Seeded property-based boundary generator (0 extra deps) | `v291_g3_*` (`seed = 0xB3_2910`, `64` generated plan DAGs validating `DEPENDENCY_CYCLE` vs acyclic eligibility) |
| `26, 27` | Missing optional tool honesty (`UNKNOWN / INCOMPLETE`) & clean-tree receipt reuse | `v291_g3_*` (`VERIFY_REUSED` positive control + honest unavailable fallback) |
| `28, 29, 30, 31, 34, 35` | Dedicated `b3-planner` activation, inline path, plan reuse, Parent authority, honest missing capability, host command-skill reachability | `tests/config_and_routing.rs::v291_b3_planner_aliases_to_planning_and_checks_materialized_pins`, `tests/adapters_and_hosts.rs::v291_b3_planner_materializes_readonly_across_host_adapters`, `tests/eval_contracts.rs::v291_planner_convergence_and_host_reachability_contracts`, `evals/agents/b3-planner/**`, `evals/workflows/ship/v291-adaptive-planner-routing-and-parent-authority.yaml` |
| `32, 33, 42` | Conflicting write ownership serialization & `A -> B -> C` invalidation preserving `D` | `v291_g4_planner_orchestration_and_historical_b3_scenarios_28_to_44` (`check-wave --partition`, `unaffected=D`) |
| `36, 37, 38, 39, 40, 41, 43, 44` | Same task ID across runs, cross-namespace isolation, valid reuse vs stale fallback, producer change revocation, unrelated change preservation | `v291_g4_*` (`ship` vs `research-ship` markers, stale `--reuse-from` fresh exec, `SCOPE_MODIFIED_AFTER_COMMIT`, `valid_completed=A`) |
| Readiness | Invalid readiness token, stale `plan_version`, unsupported `ready`, draft `completed` | `tests/plan_intelligence.rs::v291_run_check_rejects_invalid_draft_stale_and_unsupported_readiness` |

**Representative product-repository coverage:** frontend/backend integration (`OrderDto` + `OrderCard.tsx`), API response contracts, business-rule combinations (single-variable isolation + pairwise rules in `spec-checklist.md` & `test-quality.md`), DB atomic rollback & retry idempotency, config/env host adapter differences, UI state rendering (`loading`/`empty`/`error`/`success`), and refactoring consumer-contract preservation (`refactoring/SKILL.md` + `symbol-check`).

## 3. Observation-Boundary (`A / B / C`) Quality Metrics & Reproducible Protocol

| Boundary | Candidate Identity | What Is Recorded |
| --- | --- | --- |
| **A (Pre-review)** | `HEAD` + tree hash before `b3-reviewer` starts | Convergence-caught gaps (`MISSING/PARTIAL/CONTRADICTS/UNREQUESTED/UNVERIFIED`), escaped pre-review defects, `HIGH/CRITICAL` defects, requirement/edge/integration omissions, planner/worker dispatch counts, verify reuse |
| **B (Post-internal-review)** | `HEAD` after internal review + remediation | Review/remediation rounds, fix-induced regressions, review/fix tokens (if host emits telemetry; else `UNKNOWN`) |
| **C (Final independent grading)** | Final candidate SHA vs hidden grading checks | First-pass acceptance, final confirmed defects, total delivery tokens (`UNKNOWN` when unmeasured), elapsed time |

- **Deterministic harness unit test:** `tests/plan_intelligence.rs::v291_g5_observation_boundaries_abc_and_quality_metrics_benchmark` validates schema math, denominators, and `None -> UNKNOWN` honesty (never coercing unobserved tokens to `0`).
- **Reproducible `A / B / C / D` live comparison protocol (when live LLM runs are available):**
  1. Prepare isolated clones of the same fixture corpus for `(A) origin/main`, `(B) v2.9`, `(C) v2.9.1`, and `(D) v2.9 + v2.9.1` with identical starting commits, checks, model routing, and task budgets.
  2. Keep grading checks strictly outside candidate workspaces.
  3. Record candidate commit/tree identity and observations at Boundaries `A`, `B`, and `C` without exposing grading answers to implementers.
  4. Report `n`, variance, environment, and any unobserved metric as `UNKNOWN / NOT_VERIFIED`.
- **Aspirational benchmark targets vs current measured status:** Live multi-run LLM defect-reduction targets (`>=50%` pre-review defect drop, `>=70%` `HIGH/CRITICAL` drop, `>=85%` first-pass acceptance, `>=70%` req omissions drop, `>=60%` missed edge cases drop, `>=40%` review/fix token drop, `>=30%` total token drop) are **NOT_VERIFIED / UNKNOWN** in this offline execution. No simulated defect counts or fabricated percentages are claimed.

## 4. Verification, Isolated Multi-Host Smoke & Concurrent Integration Status

*To be updated with exact executed Step 5A–5C command results before PR creation.*
- **Full suite & release build:** `PENDING_STEP_5A`
- **Isolated temp-dir multi-host smoke (`Cursor`, `Codex`, `Claude Code`, `Antigravity`):** `PENDING_STEP_5B`
- **Concurrent `PR #102` & `feat/v2.9-review-effectiveness` temporary merge check:** `PENDING_STEP_5C`

## 5. Honest Limitations

- **Linux / macOS CI:** Not executed locally on Windows; awaits GitHub Actions CI after PR creation.
- **Live IDE / Cloud Host UI Discovery:** Tested via isolated temp-dir `b3 install` / `b3 sync` materialization only; live Cursor/Codex/Claude Code/Antigravity UI sessions are `NOT_VERIFIED`.
- **Live LLM `A / B / C / D` Metrics & Token Telemetry:** `UNKNOWN / NOT_VERIFIED` (requires live billed multi-run execution).
- **Optional External Mutation/Property Tools (`cargo-mutants`, `proptest`):** Guided on demand with honest `UNKNOWN / INCOMPLETE` fallback when absent; zero mandatory Cargo dependencies added.
