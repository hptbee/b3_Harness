# v2.6 adaptive autonomy validation

Baseline: v2.5.0 at `8c1af50c`. Guidance keeps the existing `inline`, `notes` and `detailed` fields. The engineering principles own brief depth. Native guards continue to own scope/risk, routing, wave admission, evidence freshness and policy decisions. The agent decides how to investigate and assess the result.

## Instruction comparison

| Case | v2.5 instruction path | v2.6 instruction path |
| --- | --- | --- |
| Clear implementation | Command repeated specification thresholds, inline routing and wave mechanics. The low-risk path already avoided a separate spec. | Command supplies one authorized outcome and delegates gates to problem-solving. Resolve routing before inline work; use current scoped evidence and one independent reviewer where eligible. |
| Root-cause debugging | Command repeated scout procedure; skill prescribed a sequence spanning logs, configuration, environment and hypotheses. | The skill requires reproduction, a broken invariant, an evidenced cause, verified fix and bounded attempts. The agent chooses the cheapest diagnostic that distinguishes causes. |
| Single-pass review | Command and skill each prescribed local dispatch/guards, and the skill listed five ordered passes. | Target and guards precede independent coverage. Reviewer chooses inspection order, reuses compatible scope/receipt evidence and follows native specialist recommendations. Known large scopes go directly to inventory. A size discovered as large also needs matching inventory and independent unit coverage. |
| Shared or risky delivery | Ship selected approach depth and recorded dependencies, fingerprints, gates and receipts. | The same artifacts remain required where applicable. New evidence can promote an inline task to detailed and trigger design review. Full verification follows scope and risk even when guidance is light. |

Static LF bytes from `b3 context measure --strict` on the same host and checkout layout. The v2.6 column reflects the integrated instruction tree.

| Load | v2.5.0 | v2.6.0 |
| --- | ---: | ---: |
| Always-on | 13,779 | 13,658 |
| Ship core | 9,033 | 9,433 |
| Research Ship core | 10,151 | 10,034 |
| Review loop operating load | 8,279 | 8,274 |
| Standalone Plan | 5,385 | 5,396 |
| Standalone Implement | 5,219 | 5,014 |
| Standalone Debug | 5,210 | 4,331 |
| Standalone Review | 4,840 | 4,993 |
| Standalone Refactor | 5,571 | 5,544 |
| Standalone Verify | 4,640 | 4,606 |

Both measurements had zero budget warnings. These are file bytes. Ship core excludes the dispatcher. The inline path now consults its model and effort section when deciding eligibility. Runtime tokens, billed cost, matched latency and numerical retry savings are UNKNOWN.

## Regression evidence

Native tests exercise guards and CLI behavior. Declarative cases and local path probes illustrate policy and expected decisions. They do not measure whether a model will follow a prompt in production.

- **01–05: Local execution.** Synthetic single-file Rust, CSS and docs edits reported XS/LOW and scoped verification. A one-line workflow instruction edit reported XS/LOW and full verification. A three-file feature probe reported MEDIUM risk and scoped verification. `v25_f01_f02_xs_low_full_escalation_and_scoped_manifest_ignored_cfg_freshness` covers full-scope escalation and stale config evidence. `routine-xs-no-extra-gates.yaml` describes the no-extra-artifact inline path.
- **06–10: Uncertainty, risk and recovery.** Debugging contract checks retain the cause and failed-attempt stop. Synthetic auth and migration changes reported CRITICAL and HIGH with full verification. `pre-code-complexity-trigger.yaml` requires promotion and design review after a small task grows. `core_check_wave_rw_protected_and_partition`, `mid_wave_resume_preserves_fresh_receipts_and_invalidates_only_stale_approaches` and `s01_resume_multiple_commits_and_ancestry_validation` cover conflicts and resume.
- **11–14, 22–23: Routing.** `adaptive_routing_tiers_aliases_hosts_risk_floor_fallback_and_honesty`, `invocation_inherit_overrides_routing_escalation_hosts_conflicts_and_leaves_default_unchanged`, `bounded_escalation_triggers_and_caps` and `host_tier_reasoning_routes_same_model_and_preserves_layered_overrides` cover unknown model evidence, inheritance, model and same-model effort escalation, ordinary test failures and fallback.
- **15–19, 24: Review and completion.** The convergence suite exercises Bugbot modes, atomic reservations, stale results and unchanged evidence, including `v245_bugbot_off_auto_required_modes_and_reuse_b01_to_b08` and `v25_unchanged_code_defect_unmasked_by_prior_fix_and_unchanged_reuse`. The `independent-reviewers-preserved.yaml` fixture and review contracts require incomplete status when HIGH/CRITICAL independent review is unavailable. `s02_stale_verify_changed_contracts_and_failed_logs` covers stale or failed verification. The pre-code complexity fixture checks that scope promotion does not depend on the model.
- **20–21: Ambiguity and precedence.** Clarification fixtures and the precedence contracts preserve explicit user intent and isolate material ambiguity. `config_five_layer_precedence_and_sources_json` checks native precedence; the PR/governance suites exercise explicit authorization and exact evidence.

## Observed in Codex

- The user invoked `$b3-ship` and supplied the skill body. The orchestrator followed the canonical Ship workflow from an isolated checkout and created native run state. Automatic skill discovery on an untagged prompt was not exercised.
- The coverage scout completed a bounded read-only brief at `gpt-6.1-terra` / `medium`. The standalone instruction worker completed a disjoint write brief at `gpt-6.2-sol` / `medium`. Independent guidance review completed at `gpt-6.2-sol` / `high` and found actionable gaps that were corrected. Codex local child turn metadata confirmed the model and effort for these roles.
- The parent used a detailed brief for this multi-file instruction-contract change and retained review, native scope, and verification gates. The brief for the coverage scout was minimal and the implementation brief was balanced. These observations do not establish a matched runtime comparison across all three depths.
- Cursor, Antigravity and Claude Code behavior was exercised through existing adapter tests. Live activation on those hosts and native Cursor Bugbot remain NOT_VERIFIED.

## v2.5.1 integration

PR #95 integrates main at `d120c0ec3c91` (PR #94). Cargo.toml and Cargo.lock remain at 2.6.0 and the changelog retains both version entries. The combined workflows use the v2.6 model/effort and risk gates with v2.5.1 fast-path review in all three Bugbot modes. The parent reserves native dispatch, and Ship reconciles evidence on clean committed HEAD even for a single task. Standalone implementation applies the review policy after either inline or worker builds.

The former preview findings are covered by merged v2.5.1. Release evidence excludes PR merge runs. Local proof checks run on an isolated pinned commit and revalidate checkout state before emitting proof. Strict duplicate-key checks remain at the existing trust boundaries. The native suite includes release-proof, strict JSON, Bugbot mode and post-commit regression cases. Remote release execution and live native Cursor Bugbot remain `NOT_VERIFIED`.
