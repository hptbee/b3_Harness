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
| Readiness | Invalid readiness token, stale `plan_version`, unsupported `ready`, draft `completed`, Round-2 `R1–R6` | `tests/plan_intelligence.rs::v291_run_check_rejects_invalid_draft_stale_and_unsupported_readiness`, `pr104r2_*`; `tests/run_intelligence.rs::pr104_research_ready_uses_the_documented_units_table`, `pr104_research_ready_stage_and_source_controls`, `pr104_replan_retains_proven_active_worker_with_ready_approach`, `pr104_replan_active_worker_negative_controls`, `pr104r2_*` |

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

### 4.1 Full Verification Suite & Release Build (Post-`F01–F06`, Round-2 `R1–R6`, Round-3 `N1–N4` & Round-4 `F1–F3` Remediation)

- **PR #104 review 1 (`31eb807`) `F01–F06` RED → GREEN proof:** Applied `PR104-31eb807-regressions.patch` before any production edits:
  - Pre-fix (RED): `8/8` failed (`run_intelligence pr104_` `0/2`; `plan_intelligence pr104_` `0/5`; `adapters_and_hosts v291_b3_planner_materializes_readonly_across_host_adapters` `0/1`).
  - Post-fix (GREEN): `8/8` passed, plus sibling/negative controls (`pr104_research_ready_stage_and_source_controls`, `pr104_replan_active_worker_negative_controls` including pending-task `plan_version` mismatch, `pr104_sibling_controls_and_freeform_compat`, `pr104_cross_run_and_cross_namespace_guard_isolation`, and `b3 sync --host claude` + forbidden write/shell/task tool checks).
- **PR #104 review 2 (`77134f4`) `R1–R6` RED → GREEN proof:** Applied `PR104-77134f4-regressions.patch` before any production edits:
  - Pre-fix (RED): `6/6` failed (`run_intelligence pr104r2_` `0/3`: `pr104r2_active_worker_cannot_reuse_changed_plan_input`, `pr104r2_future_dispatch_does_not_survive_plan_rollback`, `pr104r2_research_only_never_admits_implementation_phase`; `plan_intelligence pr104r2_` `0/3`: `pr104r2_producer_description_cannot_satisfy_a_contract`, `pr104r2_explicit_empty_output_invalidates_only_the_affected_chain`, `pr104r2_template_failure_criterion_requires_real_content`).
  - Post-fix (GREEN): `6/6` passed plus positive/negative sibling controls (`run_intelligence pr104` `8/8` incl. `pr104r2_controls_dirty_inputs_rollback_and_valid_research_impl`; `plan_intelligence pr104` `12/12` incl. `pr104r2_controls_contract_comments_fingerprints_and_templates`, `pr104r2_bracketed_contract_tokens_invalidate_fingerprints` for `R2-A1` `split_csv_list` reuse, and updated `pr104_cross_run_and_cross_namespace_guard_isolation` using `mode: research+implement` + `implication: impl` while preserving `MISSING_VERIFY_RECEIPT` rejection).
- **PR #104 review 3 (`f522165`) `N1–N4` + follow-up `SEC-R3-01`/`R3-A1`, `SEC-R3-02` RED → GREEN proof:** Applied `PR104-f522165-regressions.patch` before any production edits:
  - Pre-fix (RED): `5/5` failed (`run_intelligence pr104r3_` `0/4`: `pr104r3_progress_table_cannot_expand_dispatch_write_scope`, `pr104r3_pending_row_still_checks_active_dispatch_reads`, `pr104r3_consumed_file_is_a_freshness_input`, `pr104r3_completed_research_rechecks_declared_inputs_without_approach`; `plan_intelligence pr104r3_` `0/1`: `pr104r3_parenthetical_comma_does_not_declare_output`).
  - Post-fix (GREEN): `5/5` passed plus bounded sibling audit tests (`run_intelligence pr104r3_` `5/5`, `plan_intelligence pr104r3_` `2/2`).
  - Round-3 review follow-up fixes (RED → GREEN):
    * `SEC-R3-01` / `R3-A1` (`src/guard/plan.rs:1535-1538`): `pr104r3_utf8_whitespace_before_task_ref_colon_does_not_panic` reproduced byte-index panic inside `'\u{a0}'` (bytes `6..8`) in `collapse_task_ref_colon_ws`; fixed via `char_indices().rfind(...).map(|(i, c)| i + c.len_utf8())`.
    * `SEC-R3-02` (`src/guard/packets.rs:941` + `src/guard/runs.rs:1114`): `pr104r3_qualified_owned_bare_filename_stays_freshness_input` reproduced `T002` missing `STALE` freshness invalidation on `T001:Makefile` when `T001` owned `Makefile` and declared `Produces: Makefile`; removed the contradictory `!logical_contracts.contains(...)` exclusion so line 941 matches line 954's fail-closed unqualified rule (now emitting `T002:STALE: committed change in watched_paths (Makefile)` and `STALE_ACTIVE_WRITER`), and added `is_safe_plan_rel_path(&np)` in `active_table_matches_dispatch`.
  - Root-cause shared fixes: (`N1`) `active_table_matches_dispatch` enforces `writes_ok` (+ `is_safe_plan_rel_path`) and `evaluate_task_proofs` derives `effective_owned` strictly from `active_rec` (`SHARED_READ_ONLY` = empty, non-empty `rec.write_paths`, else `task.scope`), never `at.write_paths` or `row.scope`; (`N2`) `evaluate_task_proofs` looks up `active_rec`/`active_at` before progress rows and enforces input freshness across pending, missing-row active dispatch, active, verified, and completed/output-ready/integrated states (including `research-ship` units without `## Approach`); (`N3`) unified `packets::collect_task_consumed_fs_paths` reused by `--packet`/`--resume-packet`, `effective_watched`, and `ACTIVE_WRITER_PATH_OVERLAP`; (`N4`) depth-aware `split_top_level_csv` / `split_structured_contract_items` + UTF-8-safe `collapse_task_ref_colon_ws` + prose-tail stopping in `parse_structured_contract_items_inner` so parenthetical commas, unclosed parens, semicolons, dashes, trailing prose, and non-task-ref colons never declare outputs or satisfy `UNMAPPED_CONTRACT`.
- **PR #104 review 4 (`ec7d2d7`) `F1–F3` RED → GREEN proof (table-driven regressions):**
  - Pre-fix (RED): `0/4` passed (`tests/plan_intelligence.rs::pr104r4_f3_unified_consumes_spaced_and_route_paths_table`, `tests/run_intelligence.rs::pr104r4_f1_completed_input_freshness_anchor_table`, `pr104r4_f2_symmetric_active_worker_overlap_table`, `pr104r4_f3_runtime_spaced_and_route_inputs_table`).
  - Post-fix (GREEN): `plan_intelligence pr104` `16/16` PASS (incl. non-canonical producer ID + spaced path rows `PRODUCER: src/my file.rs`, `SEC-R4-03`, `SEC-R4-04`), `run_intelligence pr104` `18/18` PASS (incl. `empty_agent_matching_fp_exited_dispatch` and `pr104r4_sec_dispatch_context_fail_closed_and_approach_id_guard`; all prior `R1–R6` & `N1–N4` preserved).
  - Round-4 delta-review follow-up fixes (RED → GREEN):
    * `SEC-R4-01` / `R4-A1` (`src/guard/runs.rs`): `load_optional_dispatch_context` now returns `Result<..., B3Error>`, inspects `symlink_metadata` (only `NotFound` maps to `Ok(None)`), and fails closed (`DISPATCH_FAIL`) on symlink/reparse, oversize, or invalid UTF-8 `plan`/`evidence-index`/`progress`/`approach` files.
    * `SEC-R4-02` (`src/guard/runs.rs`): skips/flags `!is_valid_task_id(&row.id)` before joining `approach/{row.id}.md` in both `load_optional_dispatch_context` and `run_check` (`invalid_approach_task_id`).
    * `SEC-R4-03` (`src/guard/plan.rs`): `is_valid_spaced_fs_path` rejects leading `/` or `\` and runs `is_safe_plan_rel_path(&norm)` after `normalize_path_value(s)`.
    * `SEC-R4-04` (`src/guard/plan.rs`): `push_interface_entry` splits directives via `split_top_level_semicolons` (depth 0 for `()`/`[]`/`<>`) so parenthetical semicolons cannot suppress trailing `Consumes:`.
    * `R4-A2` + `b3-reviewer` `LOW` (`src/guard/runs.rs`): `run_dispatch` falls back to `task.scope` for empty non-read-only `active.write_paths` (matching `reconcile_reservations`); removed redundant `&& rec.agent_id == row.impl_agent` so `dispatch_fingerprint`-only matching on exited `completed` `.dispatch` rows works when `impl_agent` is empty.
  - Root-cause shared fixes: (`F1`, `src/guard/runs.rs`) completed/output-ready/integrated/`verified` input freshness anchor no longer falls back to `last_sha` when `approach_at_sha` is absent; derives `fresh_anchor` from earlier ancestor of explicit `row.base_sha` and latest matching exited `completed` non-isolated `.dispatch` `rec.base_sha` (matching `impl_agent` or `dispatch_fingerprint`), keeping `owned_watched` anchored at `last_sha` and falling back empty `task_base` to `fresh_anchor`; (`F2`, `src/guard/runs.rs`) shared `collect_effective_task_read_inputs` + `load_optional_dispatch_context` wired symmetrically into `reconcile_reservations` (`ReservationSummary.dispatch_read_paths` keeps packet read-only display distinct from effective overlap reads), `reconcile_dag_and_blockers` (both candidate and reservation sides), and `run_dispatch` (reader-first & writer-first on `same_wr`, preserving isolated worktree independence); (`F3`, `src/guard/plan.rs` + `src/guard/packets.rs`) unified inline/nested `Consumes:` and `consumed_outputs:` through a `parse_plan_markdown` post-pass using full `declared_ids` + `owned_all` (preserving placeholders on `Err` for `validate_plan`), delegated `packets::collect_task_consumed_fs_paths` to `plan::parse_structured_contract_items_with_context`, preserved valid spaced paths and framework route segments (`src/pages/[id].tsx`, `[id]/page.tsx`, `src/app/(auth)/login.tsx`), and added `saw_produces_directive` so prose-only `Produces:` cannot fall back to `DeclaredProduces::Undeclared`.
- **Test count reconciliation (`31eb807` `553` vs `573`):** Programmatic re-sum of the `31eb807` test log yields `184` unit + `389` integration = **`573` passed, `0` failed**; the previously written `553` was a manual addition typo (no missing or failed tests).
- `cargo fmt --all -- --check`: **PASS** (`FMT_OK`, exit `0`).
- `cargo clippy --all-targets -- -D warnings`: **PASS** (`CLIPPY_OK`, exit `0`, `0` warnings; Rust 1.75 MSRV clean).
- `cargo test` (parsed programmatically from executed `full.verify.log`, expected `607` after Round-4b `T002`/`T004` commits — see `full.verify.log` receipt):
  - Unit tests (`src/lib.rs`): `184 passed` (`src/main.rs`: `0`; doc-tests: `0`).
  - Integration binaries (all `13` existing CI-sharded targets, `423` total): `adapters_and_hosts` `35`, `bootstrap_lifecycle` `14`, `config_and_routing` `26`, `eval_contracts` `23`, `guard_security_and_behavior` `42`, `hook_integration` `25`, `merge_policy_security` `28`, `native_core_behaviors` `33`, `plan_intelligence` `31`, `pr_feedback_lifecycle` `29`, `review_convergence_acceptance` `28`, `run_intelligence` `91`, `state_home_worktrees` `18`.
- `cargo build --release`: **PASS** (`SA_RELEASE_OK`, exit `0`, `1m 59s`).
- `target/release/b3.exe context measure --strict`: **PASS** (`SA_CTX_EXIT=0`, `always_on_total = 13,636 B`, `research_ship_refs = 11,886 B`, `agents_roles_total = 10,243 B`, `max_skill_file = 3,931 B`, `warnings = 0`).

### 4.2 Isolated Temp-Dir Multi-Host Smoke Verification

Executed strictly inside disposable `$env:TEMP` roots (never touching user `~/.cursor`, `~/.gemini`, or `~/.b3/config.toml`; cleaned up after run):
- `b3 install global install|verify --host all`: **PASS** (`cursor` `skills=25 commands=14 agents=6`, `b3-planner.md` has `readonly: true`; `antigravity` `skills=39 agents=6 rules_bytes=5585`, `b3-planner.md` frontmatter has `tools: [read_file]` with no write tools).
- `b3 install product --host cursor|codex|claude|antigravity`: **PASS** (all 4 hosts exit `0`).
- `b3 sync` + `b3 sync --verify-only` in 4 separate clones: **PASS** (all 4 hosts exit `0`; Cursor exposes `readonly: true`, Claude exposes `tools: Read, Glob, Grep` + `readonly: true`, Codex links 39 flattened skills, Antigravity writes `.agents/skills.json` with 39 visible `SKILL.md` entries).

### 4.3 Concurrent 3-Way Integration Check (`PR #102` + `PR #103` + `PR #104`)

Round-4 rehearsal executed inside a disposable detached worktree (`%TEMP%\b3-pr104-r4-3way`, removed cleanly afterward; never merged into `feat/v2.9.1-implementation-quality` or sibling branches):
- **Remote refs verified:** `origin/main` = `f0aff4b35fa70b99ae2e1c92bb6edc9305c27a88` (`PR #102` @ `ac947606ecaafbb1e63acf61927795d00e37831d`, `MERGED`, identical tree: `git diff --stat origin/main ac947606` empty); `PR #103` (`origin/feat/v2.9-review-effectiveness`, `OPEN`) tested at `628b22674a48cd8e3378c290d53dd688c385a28f` (full 16-binary run) and then updated remote HEAD `232f1b1aab5685cd6ca61b8865733a06ba137fd0` (which merges `origin/main` `f0aff4b3` and adds `f3ec1f4`: `ledger.rs`, 12 orthogonal lines in `runs.rs`, `review_convergence_acceptance.rs`).
- **Structural & contract reconciliation:**
  - `#102` moved `canonical_research_stage`, `research_stage_matches`, `progress_matches_dispatch`, and `active_table_matches_dispatch` to `src/guard/paths.rs`; dropped the duplicate block from `src/guard/runs.rs`, kept `#102`'s `paths.rs::active_table_matches_dispatch_ci` (which already enforces `writes_ok` via `dispatch_paths_covered_by`, `!(rec.mode == "SHARED_READ_ONLY" && !row.write_paths.is_empty())`, and `reads_ok`), wired the 2 `progress_matches_dispatch_ci` calls, and added `is_current_run: bool` to `check_worker_conflict` so cross-run claims at line `2179` cannot inherit current-run `disp_plan_opt`/`disp_prog_opt` reads on colliding task IDs.
  - `#103`'s `MISSING_REVIEW_EVIDENCE` gate was preserved untouched (zero weakening, no `has_review_col` exemption needed because all `#104` completed/verified `## Units` fixtures carry `| review | PASS |`).
  - Combined `#103` + `#104` prose conflict trim inside the disposable worktree (`workflows/ship.md` = `9,488 B`, `workflows/research-ship.md` = `9,457 B`, `workflows/feature-implementation.md`, and `skills/engineering/problem-solving/SKILL.md`) keeps `b3 context measure --strict` at `warnings = 0` (`always_on_total = 13,636 B`, `research_ship_refs = 11,949 B`, `agents_roles_total = 10,103 B`, `max_skill_file = 3,931 B`) while preserving all literal contract substrings checked by `eval_contracts`.
- **Full 16-binary run on `3da373a` (`#102` `ac947606` + `#103` `628b2267` + `#104`):**
  - `cargo fmt --all -- --check`: **PASS** (`3WAY_FMT_OK`).
  - `cargo clippy --all-targets -- -D warnings`: **PASS** (`3WAY_CLIPPY_OK`, `0` warnings).
  - `b3 context measure --strict`: **PASS** (`warnings = 0`).
  - `cargo test --no-fail-fast`: initial run `674 passed, 6 failed, 0 ignored` (all 6 in `eval_contracts` due to trimmed prose substrings); after restoring exact substrings inside `$intWt`, `eval_contracts` re-ran **`24/24` PASS** → combined **`680` passed, `0` failed, `0` ignored** across all 16 binaries (`--lib` `194`, `main` `0`, `adapters_and_hosts` `35`, `bootstrap_lifecycle` `14`, `config_and_routing` `26`, `eval_contracts` `24`, `guard_security_and_behavior` `42`, `hook_integration` `25`, `merge_policy_security` `30`, `native_core_behaviors` `33`, `plan_intelligence` `31`, `pr_feedback_lifecycle` `29`, `review_convergence_acceptance` `49`, `run_intelligence` `130`, `state_home_worktrees` `18`, doc-tests `0`).
- **Delta-affected verification on latest `#103` (`232f1b1a` + `#104`):**
  - `git apply --3way`: **PASS** (`APPLY_EXIT=0`, `0` conflicts).
  - `fmt --check`, `b3 context measure --strict` (`warnings = 0`), `clippy --all-targets -- -D warnings`: **PASS** (`0` warnings).
  - Delta-affected binaries (`5` bins): **`435` passed, `0` failed, `0` ignored** (`--lib` `194`, `eval_contracts` `24`, `plan_intelligence` `31`, `review_convergence_acceptance` `56` incl. `+7` new `f3ec1f4` tests, `run_intelligence` `130`).

**6-axis semantic compatibility assessment (`v2.9.1` vs `PR #103` / `v2.9`):**
1. **Planning vs review requirements:** Disjoint — `v2.9.1` owns `Preflight`/`Spec`/`Plan`/`b3-planner`; `v2.9` owns review perspectives/convergence.
2. **Implementation convergence vs independent review:** Explicit handoff — convergence is implementer-side pre-review only and never substitutes for `v2.9` independent review.
3. **Verification contracts vs review evidence:** Clean — `v2.9.1` preserves `verify-run`, `verify-check`, and `review-ledger` semantics untouched.
4. **Readiness vs completion semantics:** Orthogonal — `v2.9.1` tightens `readiness` in `runs.rs` without altering `v2.9` review PASS verdicts.
5. **Agent registration & dispatch:** Additive — `b3-planner` (`planning` route) adds the 6th role without altering `b3-reviewer`, `b3-fixer`, or specialist roles.
6. **Context & execution overhead:** Post-merge rebase MUST carry forward the `workflows/{ship,research-ship,feature-implementation}.md` and `skills/engineering/problem-solving/SKILL.md` prose trims and re-check `b3 context measure --strict` (`always_on_total <= 13,658 B`, `ship.md <= 9,500 B`, `research-ship.md <= 9,500 B`, `warnings = 0`).

**Recommended merge order:** `PR #102` (merged as `f0aff4b3`) → `PR #103` (`v2.9`) → `v2.9.1` (rebase the 7 conflict files onto `main`, drop duplicate helpers from `runs.rs`, wire `progress_matches_dispatch_ci` + `is_current_run`, keep `paths.rs::active_table_matches_dispatch_ci` `writes_ok` and `#103` `MISSING_REVIEW_EVIDENCE`, and re-run `cargo test` + `b3 context measure --strict`).

## 5. Honest Limitations

- **Linux / macOS CI:** Not executed locally on Windows; awaits GitHub Actions CI after PR creation.
- **Live IDE / Cloud Host UI Discovery:** Tested via isolated temp-dir `b3 install` / `b3 sync` materialization only; live Cursor/Codex/Claude Code/Antigravity UI sessions are `NOT_VERIFIED`.
- **Live LLM `A / B / C / D` Metrics & Token Telemetry:** `UNKNOWN / NOT_VERIFIED` (requires live billed multi-run execution).
- **Optional External Mutation/Property Tools (`cargo-mutants`, `proptest`):** Guided on demand with honest `UNKNOWN / INCOMPLETE` fallback when absent; zero mandatory Cargo dependencies added.
