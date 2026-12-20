# v2.9 Review Effectiveness & Total Delivery Cost Optimization validation

Baseline: `main` at `d37eb90` (`v2.8.1`). Historical case studies: B3 Harness PR `#100` (7 remediation rounds) and PR `#101` (10 remediation rounds, including findings discovered after an `XL`/`CRITICAL` review loop reported `PASS`), analyzed strictly as general defect-escape patterns with zero repository-specific review policies.

## Root-cause gap analysis (`G1`–`G5`)

| Gap | Location | Baseline defect / escape mechanism | Fix delivered |
| --- | --- | --- | --- |
| **G1** | `src/guard/runs.rs` | Task `review` cell validation checked negative values only, allowing empty or missing positive review status on completed tasks to look clean. | Enforced positive review evidence on completed/verified task rows; verification receipts alone never certify mandatory review. |
| **G2** | `src/guard/runs.rs`, `src/guard/plan.rs` | `CANDIDATE_READY` diverged from `VERIFIED_AND_REVIEWED`, missed live/declared `HIGH`/`CRITICAL` and `L`/`XL`/`XXL` ledger + `INDEPENDENT` requirements, and missed post-ledger candidate drift invalidation. | Unified `VERIFIED_AND_REVIEWED` and `CANDIDATE_READY` with merged declared/live risk and size gates (`merge_declared_risk`, `merge_declared_size`), requiring `INDEPENDENT` ledgers for `HIGH`/`CRITICAL` and rejecting post-review drift. |
| **G3** | `src/guard/ledger.rs` | `cross_unit_tree_hash` covered `contract_files` only — non-contract unit edits after L3 cross-unit `REVIEWED` stayed fresh (PR `#101` pattern). `review.bugbot = "off"` also skipped `base_sha` ancestry validation on working-tree ledgers. | Bound `cross_unit_tree_hash` to the full reviewed scope, added `final_review_tree_hash` freshness invalidation when `final_review_status=REVIEWED` (optional if omitted for legacy ledger compatibility; reset to `none` on non-`REVIEWED`), and enforced `base_sha` ancestry even when `review.bugbot = "off"`. |
| **G4** | `src/guard/merge_policy.rs` | When `auto_merge != "authorized"` and `review.bugbot = "off"`, omitted or `UNKNOWN` `--review-status` could satisfy `PR_READY` without positive review evidence. | Mirrored local `need_ledger_for_review` fail-closed checks on `auto_merge=disabled`, rejecting omitted/`UNKNOWN` review status while preserving explicit `--review-status PASS` compatibility when `bugbot = "off"`. |
| **G5** | Canonical prompts & skills | Quality rules were fragmented between `agents/b3-reviewer.md` and `skills/engineering/code-review/SKILL.md`; reviewers could stop at the first blocker, fixers patched symptoms without sweeping sibling surfaces (PR `#100` pattern), behavioral coverage went unrecorded, and final reviews risked anchoring on prior `PASS` verdicts. | Centralized canonical review quality in on-demand `skills/engineering/code-review/references/review-quality.md` (`0 B` always-on delta), integrated across all 5 review commands and both reviewer/fixer roles, with `A007` executable parity checking against `src/guard/scope.rs`. |

## Architecture & canonical changes delivered

- **Deterministic review guidance (`src/guard/scope.rs`, `src/guard/inventory.rs`):** `derive_review_guidance` emits `recommended_perspectives` (`A`–`E`), applicable subsets of the 15 canonical `required_behavioral_dims`, `final_review_required`, and the 4 `final_review_triggers` (`high_or_critical_risk`, `contract_or_invariant_change`, `substantial_integrated_change`, `cross_boundary_change`) from `diff-scope` and `review-inventory`.
- **Behavioral coverage & final-review ledger gates (`src/guard/ledger.rs`, `src/cli.rs`):** Optional backward-compatible `--behavioral-coverage` (`VERIFIED`, `INSPECTED`, `N_A(<reason>)`, `UNVERIFIED`) and `--final-review-status` flags validate against live `derive_review_guidance` on `check`, rejecting `UNVERIFIED`, empty/`none`/waiver `N_A(...)`, and `N_A` on `HIGH`/`CRITICAL` security/integrity dimensions or required final reviews.
- **Unified quality standards (`T002`):** On-demand `skills/engineering/code-review/references/review-quality.md` (`11246 B` LF) defines P1–P5 checks, adaptive perspectives `A`–`E`, 15 behavioral coverage dimensions, 9-surface sibling remediation, delta+impact re-review with RED-to-GREEN preference, finding classification/convergence rules, follow-up `RESOLVED | UNRESOLVED | NEW` revalidation for standalone `/b3-review`, and anti-anchored fresh independent final review across `/b3-review`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, and `/b3-audit`.
- **Executable parity (`A007`):** `tests/eval_contracts.rs::v2_9_review_effectiveness_and_deterministic_enforcement_contracts` extracts all 4 perspectives, 15 `required_behavioral_dims`, and 4 `final_review_triggers` from whitespace-normalized `src/guard/scope.rs::derive_review_guidance`, verifies them inside `review-quality.md` sections `§3`, `§4`, and `§7`, and keeps `always_on_total <= 13658 B`.
- **Cumulative final-review remediations:** Hardened `sync_ledger_blockers` & coord locking for standalone `--final-review-status` (`R001`, `SEC-01`), fail-closed committed scope re-check in `src/guard/runs.rs` (`R002`), local `auto_merge=disabled` target base binding when `--base-sha` is omitted (`R003`, `SEC-08`), `budget_status` enum validation (`SEC-03`), bounded non-link spaced `k = v` fallback in `init --force` (`SEC-07`), unbalanced `)` rejection in `parse_behavioral_coverage_entries` (`SEC-10`), opt-in `b3-review-ledger-v1` compat wording (`A001`, `SEC-02`, `R004`), and `workflows/ship.md` final-ledger scope alignment (`A002`).
- **Bugbot & multi-host compatibility:** Preserves `review.bugbot` `off | auto | required` semantics, Cursor native Bugbot priority when enabled/available, and thin adapter generation across Cursor, Codex, Claude Code, and Antigravity.

## Before vs. After behavior comparison

| Tier | Before (`v2.8.1` at `d37eb90`) | After (`v2.9`) |
| --- | --- | --- |
| **`LOW` (`XS`/`S`)** | Fast path with 1 reviewer; empty/non-PASS task `review` cell could pass negative-only check; `auto_merge=disabled` + `bugbot=off` skipped omitted review status. | Fast path preserved (`final_review_required=false`, no mandatory ledger or specialist spam, 1 reviewer), but positive task review evidence and explicit PR review status are enforced. |
| **`MEDIUM`** | Advisory P1–P5 review without deterministic perspective or behavioral-dimension hints; delta re-review lacked explicit shared-contract invalidation guidance. | `diff-scope` / `review-inventory` emit targeted perspectives and applicable behavioral dims; `b3-fixer` sweeps 9 sibling surfaces; delta+impact re-review invalidates affected unchanged callers on contract edits. |
| **`HIGH`** | 1-task runs skipped final cross-cutting review; `cross_unit_tree_hash` only hashed `contract_files`; `HIGH` security/integrity dims had no ledger validation. | Mandatory triggered specialists, `INDEPENDENT` ledger (`SINGLE_AGENT_LIMIT` blocks `PASS`), non-waivable security/integrity behavioral dims, and anti-anchored final review including qualifying 1-task runs (`high_or_critical_risk`). |
| **`CRITICAL`** | Same `cross_unit_tree_hash` gap (PR `#101` non-contract unit edit stayed fresh) and no `final_review_tree_hash` drift invalidation after review. | Mandatory non-waivable specialists, cross-boundary verification, `INDEPENDENT` ledger, anti-anchored final review, full-scope `cross_unit_tree_hash`, and strict `LEDGER_STALE` on any post-review candidate drift. |

## Effectiveness metrics, scenarios & provenance

`EffectivenessMetrics` (`tests/review_convergence_acceptance.rs`) tracks 14 metrics with explicit denominators, observation boundaries, and `MetricProvenance` (`Measured`, `SimulatedReplay`, `Estimated`, `Unavailable`):

| Metric | Denominator | Observation boundary | Status in this run |
| --- | --- | --- | --- |
| `first_pass_acceptance_rate` | `accepted_first_pass / total_evaluated_changes` | `replay_harness` | `SimulatedReplay` |
| `initial_defect_discovery_rate` | `discovered_in_round_1 / total_seeded_defects` | `replay_harness` | `SimulatedReplay` |
| `post_ship_pass_confirmed_findings` | `confirmed_findings_after_pass` | `independent_followup_review` (else `Unavailable`) | `Unavailable` without follow-up (never assumed `0`) |
| `escaped_high_critical_defects` | `high_or_critical_confirmed_after_pass` | `independent_followup_review` (else `Unavailable`) | `Unavailable` without follow-up (never assumed `0`) |
| `repeated_root_cause_findings` | `count_per_run` | `replay_harness` | `SimulatedReplay` |
| `incomplete_fix_rate` | `incomplete_fixes / total_attempted_fixes` | `replay_harness` | `SimulatedReplay` |
| `fix_induced_regression_count` | `count_per_run` | `replay_harness` | `SimulatedReplay` |
| `false_positive_rate` | `false_positives / total_reported_findings` | `replay_harness` | `SimulatedReplay` |
| `review_remediation_rounds` | `rounds_until_terminal` | `replay_harness` | `SimulatedReplay` |
| `reviewer_dispatch_count` | `reviewer_invocations` | `replay_harness` | `SimulatedReplay` |
| `verification_and_evidence_reuse_count` | `reused_receipts_or_snapshots` | `replay_harness` | `SimulatedReplay` |
| `external_remediation_rounds` | `external_review_rounds_after_pr` | `historical_pr_or_replay` | Historical case studies only (`Unavailable` offline) |
| `total_delivery_tokens` | `billed_llm_tokens` | `offline_cli_harness_no_llm_billing` | `Unavailable` (`runtime_tokens=UNKNOWN`) |
| `total_elapsed_ms` | `wall_clock_ms` | `local_cli_execution` | `Measured` (offline CLI test only) |

### Reproducible scenario coverage (`tests/review_convergence_acceptance.rs`, `tests/run_intelligence.rs`, `tests/merge_policy_security.rs`)

- **20 mandatory scenarios (`S01`–`S20`):**
  - Offline convergence replays (`v29_effectiveness_metrics_and_twenty_scenarios_s01_to_s20`): `S01` (multi-defect round-1 discovery reduces rounds), `S02` (3-round narrow-fix baseline vs. 2-round batched sibling root-cause sweep, `consolidated_duplicates=1`), `S04` (fix-induced regression caught before `PASS`), `S08` (repeated root cause hits exact `LoopOutcome::Stuck` / `repeated_unresolved_root_cause_breaker` at round 3), `S09` (`SPECULATIVE` excluded from blockers and S0 counts), `S12` (false positive excluded from blockers and S0 counts), `S19`/`S20` (`UNRESOLVED` incomplete fix re-fixed with `fix_induced_regressions=0`, `consolidated_duplicates=1`; `RESOLVED` finding stays closed).
  - Live deterministic CLI/Git scenarios: `S03`/`S05`/`S17` (contract change triggers `LEDGER_STALE` + `contract_or_invariant_change`), `S16`/`S18` (repeated `review-ledger check` stays idempotent without extra passes), `S10` (`test_quality` + `boundary_inputs` guidance), `S11` (`XS/S` `LOW` fast path `final_review_required=false`), `S06`/`S15` (1-task `HIGH` final review, `UNVERIFIED` behavioral coverage / incomplete final review blocking `LEDGER_GATE_PASS` via `v29_guidance_behavioral_coverage_and_final_review_gates`), `S07` (non-contract unit edit staling `cross_unit_tree_hash` via `v29_g3_non_contract_unit_edit_invalidates_cross_unit_review`), `S13` (missing/unjustified specialist waiver rejection via `pr101r5_skip_must_name_the_file_that_triggered_the_specialist`), and `S14` (missing/invalid positive review status via `tests/run_intelligence.rs::v29_g1_*` and `tests/merge_policy_security.rs::v29_g4_*`).
- **Representative product-repo scenarios (`v29_product_repo_scenarios_p1_to_p4`):** `P1` React form/state + weak test (`test_quality`, `boundary_inputs`), `P2` API authz/BOLA sibling controllers (`CRITICAL`, `authz_trust_boundaries`, `final_review_required=true`), `P3` DB/cache repository + invalidation (`data_integrity`, `cache_freshness`, and `retry_idempotency`), `P4` monorepo shared DTO + cross-package consumers (`compatibility_contracts`, `final_review_required=true`).
- **Historical PR replays (`v29_historical_pr100_and_pr101_replays`):**
  - PR `#100` pattern (offline replay): `7` narrow sequential rounds vs. `2` rounds with Pass-1 full discovery and batched root-cause remediation (`SimulatedReplay`, not live LLM execution).
  - PR `#101` pattern: offline multi-round discovery replay (`2` rounds, `distinct_s0_bugs_discovered=2`), paired with the deterministic CLI guard proof `v29_g3_non_contract_unit_edit_invalidates_cross_unit_review` (non-contract unit edit after L3 `REVIEWED` fails `review-ledger --action check` with `LEDGER_STALE`).
- **YAML eval corpus:** Increased from `414` to `424` fixtures (`evals/review-loop/` `33 -> 39`, `evals/commands/` `28 -> 30`, `evals/workflows/ship/` `60 -> 62`), validated by `cargo test --locked --test eval_contracts`.

### Aspirational targets vs. current evidence

The v2.9 benchmark targets (`>=85%` first-pass acceptance, `80%` reduction in escaped `HIGH`/`CRITICAL` defects, median `<=1` external remediation round, `75%` reduction in repeated root-cause findings, `30%` total delivery token reduction, `<5%` `XS/S + LOW` overhead, and `0` always-on context growth) are **evaluation objectives**, not fabricated release results. Only the **0 B always-on context increase** (`13658 B -> 13658 B`) and deterministic guard/replay behaviors are measured here; all live LLM defect-escape, token, and latency targets require paired live-host benchmarking (`UNKNOWN` / `NOT_VERIFIED`).

## Static context & execution overhead (`b3 context measure --strict`)

Measured in canonical LF UTF-8 bytes on Windows comparing `d37eb90` (`v2.8.1`) vs. `v2.9` (`telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`):

| Metric | Baseline (`d37eb90`) | After (`v2.9`) | Delta | Warnings |
| --- | ---: | ---: | ---: | ---: |
| `always_on_total` | `13658 B` | `13658 B` | `0 B` | `0` |
| `ship_core_load` | `9651 B` | `10264 B` | `+613 B` | `0` |
| `ship_refs_load` | `5940 B` | `5953 B` | `+13 B` | `0` |
| `research_ship_core` | `10038 B` | `10183 B` | `+145 B` | `0` |
| `research_ship_refs` | `11865 B` | `11978 B` | `+113 B` | `0` |
| `review_loop_op` | `8274 B` | `8424 B` | `+150 B` | `0` |
| `review_delta_load` | `2410 B` | `2383 B` | `-27 B` | `0` |
| `review_iter_subag` | `4195 B` | `4055 B` | `-140 B` | `0` |
| `agents_roles_total` | `8388 B` | `8248 B` | `-140 B` | `0` |
| `standalone review` | `4950 B` | `4600 B` | `-350 B` | `0` |
| `standalone audit` | `10652 B` | `10199 B` | `-453 B` | `0` |

`skills/engineering/code-review/references/review-quality.md` (`11246 B` LF) is loaded strictly on demand and adds `0 B` to `always_on_total`.

## Limitations & unverified items (`NOT_VERIFIED`)

- Executed locally on Windows x64 only; Linux and macOS native test suites were not run here.
- Live multi-host IDE orchestration runs across Cursor, Codex, Claude Code, and Antigravity remain `NOT_VERIFIED`.
- Live native Cursor Bugbot execution and availability/quota fallback remain `NOT_VERIFIED` (`review.bugbot` defaults to `"off"`).
- Live billed LLM token usage, wall-clock delivery savings, external remediation round counts, and real-world post-`PASS` escape rates remain `UNKNOWN` until measured via paired live-host benchmarks.
- Deterministic guards verify presence, binding, consistency, and freshness of review evidence — they do not prove the semantic quality of an LLM investigation.
- Pre-existing untouched `BASELINE_DEFECT` audit observations recorded during cumulative security review (deferred as out-of-scope for v2.9 per no-unrelated-audit-remediation rule): `SEC-04` (`is_rationale_boundary` omits `=`/`-`/`/` in `src/guard/ledger.rs`), `SEC-05` (`read_bugbot_coord_state` unbounded/lenient parsing in `src/guard/ledger.rs`), `SEC-06` (`read_merge_head_commits` `is_file()`/unbounded read in `src/guard/merge_policy.rs`), and `SEC-09` (`load_bounded_policy_toml` link/TOCTOU check in `src/guard/merge_policy.rs`).
