# v2.9.6 — maintainability, context authority and host inventory

Frozen source `4d7d16e40e8de52fbcbfa4e5e7caa78927af77b5`; audit only. References [Decision027](../decisions/decision-027-core-maintainability-structural-simplification.md), [findings](v2-9-6-wave0-audit.md) F08–F16/F18/F19, [master plan](v2-9-6-master-plan.md). No whole-program complexity measure or actual token telemetry.

## Hotspot ranking

67 tracked Rust files under src/tests, 221,544 logical lines (incl comments/blanks and inline tests). Touches = intersection of per-file first-parent log with fixed last 50 first-parent commits of frozen SHA (oldest 1a042d67). Function spans are declaration/closing-brace lexical approximations, not formal cyclomatic complexity. Direct test markers or consumer suites indicate potential witness coverage, never executed proof. History #109 evidence/attempt identity, #111 typed transitions, #112 contracts, #114 parse-once, #115 core hardening and #102 ownership/freshness show evolution, not automatically escaped bugs.

| Rank/path | Lines / touches | Responsibilities and large symbols (baseline lines) | Dependencies / coverage confidence | Risk, locality decision |
| --- | --- | --- | --- | --- |
| 1 guard/ledger.rs | 7,368 / 11 | run:4044–6462, 24 params; check:2781–3624; init/update, authorization, locks, evidence, cap, specialists, final | paths/verify/scope/inventory, StateLockGuard; 9 inline markers + acceptance tests; source high | HIGH trust; conditional private init-arm boundary only; #123/#127 scoped hash/lint evolution, not escapes |
| 2 guard/verify.rs | 14,385 / 16 | hash/acquire:1185–2076; check:3177–4049; redact/spool:4102–6030; owners/leases:6336–7219; run:7224–8877 | Git/fs/paths/test_proof; 36 inline + consumer tests | HIGH; keep trust-sensitive publication/order, characterize pure phase locality; no giant split |
| 3 guard/runs.rs | 9,109 / 18 | dispatch:1949; RunEvaluator:4338; proofs:5365–6533; DAG reconcile:6903; run_check:7502–8382 | paths/plan/verify/ledger/packets/cache; 11 inline + lifecycle suite | HIGH; preserve typed transitions/preloaded data; defer extraction; no generic RunContext |
| 4 guard/paths.rs | 6,604 / 13 | typed states:426–974; reservations:3008–3337; writer auth:3550–4076; progress parser:5279 | fs/git/plan/fingerprints; 10 inline | HIGH; graph and writer identity tightly coupled; KEEP, no simultaneous changes with runs/verify |
| 5 guard/plan.rs | 5,684 / 10 | parse:774–1444; contract trace:2659; PlanContractContext:3267; PreparedPlanGraph:3786; invalidation:4259–4894 | fs/fingerprints+consumers; 6 inline | MED-HIGH; existing parse-once #114; preserve canonical parser, defer duplication-prone split |
| 6 config.rs | 3,881 / 6 | apply_doc:1080–1486; run_config_cli:2906–3602 (23 args), show:2954,get:3034, route:3036–3267,set:3302,validate/init:3470/3566 | TOML/fs/git/json, typed ConfigCommand cli.rs:74, sole production caller lib.rs:88; 4 inline, config_and_routing | MED; smallest conditional extraction of route-get arm into private helper, no API change |
| 7 guard/cache.rs | 2,205 / 5 | check:552–1058, reuse :1097, recorder | verify maps/paths/git; v2.9.5-T004/T005 specific tests | HIGH semantics; KEEP until contract clear, no simultaneous perf + refactor |
| 8 guard/merge_policy.rs | 4,496 / 6 | run:1282–3186; hook auth:3802–4350 | ledger/paths/verify/scope+remote; 3 inline | HIGH; characterize freshness and authorization, do not split on size |
| 9 pr/github.rs | 5,548 / 4 | reply:3630–4020, resolve:4022, comment:4583–5275 | remote/GitHub+receipt auth; 4 inline | HIGH; preserve thread/mutation authorization and error precedence |

Paths shown relative to src. Spans indicate mixed decisions/branches and responsibility concentration, not defect counts. Ranking weighs recent change/touches, boundary impact and complexity, not LOC; best first **low-coupling** pilot is config get-route, not highest-risk ledger. No confirmed redundant code justified deletion. Test confidence is static until run and verified negative controls.

| Tests (under tests/) | Lines / touches / direct test markers | Action |
| --- | --- | --- |
| run_intelligence.rs | 22,119 / 15 / 151 | map lifecycle witnesses (sibling proof scenario :2442–3331); preserve exact names |
| review_convergence_acceptance.rs | 15,065 / 6 / 59 | :2586 multi-gate characterization; no forced split |
| guard_security_and_behavior.rs | 12,939 / 5 / 62 | containment/freshness and risk; keep independent controls |
| reliability/sequence_model.rs | 10,410 / 6 / 33 | :3103–4465 combined cancelled/failed/invalidated matrix; do not weaken |
| adapters_and_hosts.rs | 6,665 / 9 / 40 | ownership and four-host contracts |
| pr_feedback_lifecycle.rs | 6,448 / 4 / 29 | governance and idempotency |
| eval_contracts.rs | 6,260 / 16 / 30 | static text/contract vs live behavior (distinct) |
| plan_intelligence.rs | 6,243 / 7 / 44 | dependency/traceability, stale identity |

Use existing tests/common/mod.rs fixture scaffolding. First map invariant→witness→consumer→negative control in Wave 1; characterize missing assertions with failure-first tests before extracting. Do not rearrange files/test IDs only to reduce LOC. Remove duplicate setup only if equivalent and unique hostile/path/order assertions preserved. No target test count or arbitrary helper count.

### Incremental maintenance guardrails

C06 config private route helper: preserve wrapper signature, exact precedence/output (incl JSON, generic INHERITED sentinel, unsupported capability, failure paths), read-only for get; compare multi-invalid vs existing precedence, non-route fallback, host floor/inherit, no changed config files; preserve outer resolve_config once and distinct personal inheritance resolution, warning emission, JSON/non-JSON parity, operation counts/order; no extra config/Git acquisitions. Show route-only change locality and reduced exposed responsibility, not merely moving ~235 lines or a broad signature. Before/after exact config_and_routing cases in plan. C07 potential ledger init-only extraction within same file; preserve common validation/owner-write checks :4070–4114, distinct lock/acquisition order :4116–4579, existing init/force, byte output/status and cap; retain exact lock lifetime/drop order, publication failure and rollback, no extra lock/acquisition; compare stable serialized fields, normalize only proven volatile IDs/timestamps or freeze fixture. Independently establish ledger-specific locality, not inferred from config success; leave update and coord flush :6438–6450 untouched. No combined verify/runs/paths changes. Candidate pilot must demonstrate concrete locality improvement, before/after exact diagnostics/state identity and same witnesses; rollback one narrow PR. Deep verification/runs/plan/path splits defer v2.9.7 until phase behavior mapped. Existing verify run publication/locks :8191+, pre/post fingerprints :8309/:8540 preserved, no trust/freshness changes hidden in refactor.

## Guidance authority and duplication matrix

| Surface (baseline inventory) | Actual authority / activation | Overlap decision |
| --- | --- | --- |
| AGENTS and 5 rules | root always-on, normative project/safety/precedence; rules 5,094 B | KEEP, no new always-on text |
| 25 canonical skills, 85,356 B bodies/files | description-driven/explicit methods; domain + engineering | KEEP narrowly activated; debugging F04 correction must stay cap; no catalog addition |
| 14 commands + command-skill wrappers | explicit intent/stop boundary; audit/research read-only; plan-only; verify evidence; review single pass; PR comment/reply/resolve separate | KEEP 12 equal bodies (11,230 LF B) intentional mutually exclusive discovery; ship/review-loop deliberate difference direct dispatch/no extra hop |
| 6 runtime agent roles | scoped mandates, fresh independent reviewer, parent integration | KEEP; no default implementer or new review specialist |
| 15 workflow files 78,364 B | dispatch/routing/clarification/static/ship authority | KEEP; parent routes once, worker consumes matching brief, four isolation modes and continuous admission, no nested dispatch |
| 7 review-loop files 55,815 B | strategy operative, spec contract, hierarchy/convergence on demand | Clarify F03/F17 without growth in default context; avoid loading entire spec on every small task |
| docs/research/evals | explanatory provenance and deterministic/semantic test fixtures, not rules | KEEP distinct evidence levels; no runtime import |
| config and native guard | deterministic precedence, identities, evidence/permission gating; advisory routing values vs actual host | KEEP, no new snapshot/scheduler/authority |
| adapters/generated surfaces | thin bridges, manifests, native tools; root fallback, isolated installation paths | KEEP intentional host differences; no duplication of core policy |

Sources AGENTS:5–29, precedence:5–16,92–99; skill-standard:5–16; adapter README:52–65; dispatch-naming:8–47; context-routing:3–23; problem-solving:12–21; planning:10–19; code-review:12–25. Discovery/fingerprints context.rs:1001–1029,1142–1299,1387–1557; not actual loaded host context. F08 parity tests eval_contracts.rs:948–965 exact six of twelve; token checks :1043–1065. Optional tests-only mutation witness; no present divergence. F10 potential platform-dependent casefold :1287–1294; verify distinct `A/AGENTS.md` and `a/AGENTS.md` scopes and individual fingerprint changes on known case-sensitive Windows/macOS; ordinary case-insensitive alias and bridge controls. No platform witness = UNKNOWN, not confirmed bug; do not conflate with Git core.ignorecase v2.9.5-T004.

### Context measurement

Baseline native strict: 13,567 B static always-on 0 warnings. dispatch-naming 9,196/9,200; ship 9,490/9,500; context routing 2,988/3,000; debugging 3,985/4,000; problem-solving 3,972/4,000; PR feedback 3,983/4,000; strategy 5,174/5,200. Native declared standalone_rev_all 9,235 B excludes review-quality reference. Potential unique standalone review subset = command 1,449 + skill 3,316 + review-quality 12,929 + template 4,470 = 22,164 B, with dispatch 31,360 / context ref 34,348 only if activated. Implementation base 5,239 B, separate reviewer 2,533 and dispatch 9,196 if applicable, consequential Build adds build-method 4,820, convergence 3,041, testing 3,785, spec 3,341, verification 3,556 selectively. Hierarchical declared bundle 19,642 B; potential union with convergence 11,913, dispatch 9,196, quality 12,929, fixer 2,093 = 55,773 B before project packets. These are sums of named static surfaces, not actual cumulative shared context, repeated-load volume, runtime tokens or cost. Native cap checks may not prove adapter inventory (F16); existing separate contract tests cover presence. No default growth; measure actual per-phase loaded provenance only if host exposes it.

## Host/platform validation matrix (not executed live)

All host live actual current revision remains UNKNOWN. Static declarations and historical coverage are distinct from actual supported runtime. Existing candidate witnesses use `cargo test --locked --test <suite> <case> -- --exact` with actual one selected, not full suite by default.

| Host | Existing surface and witness | Live/isolated acceptance |
| --- | --- | --- |
| Cursor | .cursor skills/commands/agents/rules; adapters_and_hosts::cursor_global_lifecycle_links_guards_and_manifest_hardening, cursor_verify_detects_stale_managed_commands_and_agents | fresh session command+description selection, requested vs actual route, isolated read-only child, resume; old cursor-host-v3 report not current |
| Codex | flattened .agents/skills, role prompts; product_attach_sync_smart_b3_home_and_model_preferences, sync_flat_skill_index_preserves_non_link_content_and_fails_closed_on_invalid_links | native generated adapter proof + actual authorized host observation, no CLI invocation required for audit; historical old layout not live |
| Claude Code | CLAUDE.md + flattened skills/agents, static Read/Glob/Grep; v291_b3_planner_materializes_readonly_across_host_adapters, ia07_all_five_readonly_agents_declare_claude_and_antigravity_readonly_tools | explicit and description activation, isolation caps/hook PreCompact support; unsupported remains UNKNOWN |
| Antigravity | .agents/skills.json or flattened product/global; antigravity_plugin_and_unified_global_lifecycle, antigravity_manifest_upgrades_and_security_guards | historical older activation/pilot not current; fresh host proof or UNKNOWN |
| Cross-host | v292_build_method_sync_and_four_host_parity_no_default_implementer, installer_and_sync_refuse_r006_symlink_and_junction_escapes, config_personal_and_skip_config_init_lifecycle | isolated install/sync/upgrade/rollback with user-owned files unchanged, nested local instructions + config precedence |
| Hook/bootstrap | bootstrap_lifecycle: bootstrap_rejects_bad_checksum_malformed_ambiguous_missing_and_invalid_inputs, bootstrap_cross_target_dry_run_succeeds_and_live_install_fails_closed, bootstrap_valid_upgrade_over_in_use_binary_and_idempotent_rollback; hook_integration: pr5_claude_precompact_unsupported_hosts_and_hook_status_matrix, installer_lifecycle_user_hooks_unicode_spaces_and_opt_in_safety | explicit permission, disposable native target + exact binary/checksum, no cross-target runtime claim |

For each authorized future observation record platform/host version, binary SHA/tag, fixture revision, actual requested vs observed model/effort or UNKNOWN, trigger, direct/manual vs auto discovery, native vs real UI, child isolation, unsupported fallback blocking HIGH/CRITICAL PASS, resume/recovery and ownership. No unauthorized paid calls/install on user production machine. Capture platform source-built or release-asset availability separately; Windows x64 prebuilt v2.9.5 only, Linux/macOS source build. Actions owner-deferred. Existing install workflow targets describe capability not inventory. No support claim from dry-run alone. C11 only after feasible host/permission; integrated portability v2.9.7, same-B3_HOME upgrade/rollback v3.0 RC.
