# v2.9.6 maintenance evidence — T008 / C06 and C07

Baseline commit: `12ae0bb36ed4f97e1ce02b98a62f0104c5eed4ba` (integrated version branch after T002). Master plan v3 T008. Status: both conditional assessments complete; **KEEP / DEFER production implementation independently**. No runtime or test source change in this PR. The experiment does not establish a runtime or token benefit.

## Method and identities

Exported exact baseline with `git archive --format=zip` into three independent temporary source trees (base, config prototype, ledger prototype). No source copy was modified except its assigned prototype file. Separate temporary Cargo target directories; Rust 1.100.0 Windows x86_64-msvc, existing MSVC/SDK, `CARGO_BUILD_JOBS=3`, locked Cargo, no dependency changes, no full suite. Four build invocations (config suite in base/config, ledger suite in base/ledger) each exited zero. Exact source/test hashes (SHA-256):

| Item | Baseline | Prototype |
| --- | --- | --- |
| Archive | 1eb26e9e934c2a5f88d1d8cfe8d144e4fa4b9fb3ea4864e06db82cb359f2753c | same input archive |
| src/config.rs (C06) | a63eeee6d354690c6b23ae806cd09d6da21117dc52cb19ecd3fa2218c2f241f6 | 99fa1175df4f33807ef5805b95629221b0f950af85a5661f12aa7d8196dfaf58 |
| src/guard/ledger.rs (C07) | 21b7e94e7eaea975a5ae47cddc2d4d292bbeae0509696ca2e535954aeece842e | 99211a9860f0e7a30857f134c57ea6ab8c5fd6d7728378f8451ed9d51ec22f92 |
| tests/config_and_routing.rs | 53a81669ff746e9a71264a332d0a18997e7a0f61585afa5e05f99ed4ab979782 | same in all copies |
| tests/review_convergence_acceptance.rs | 54d6a7de74253852a415446d081e550b8f85fd8c4da2523c1d5dfc4f81f92703 | same in all copies |
| Debug b3 binary | ad1d29387e42b259401297c1f2a796fae4f54317fae34270f447ea223f1507b5 | C06 54bb931e18d6a6662253cedd69c3df9c951dc4ce500827fb1be5742c6e591273; C07 6f0282abf426dd322d63ae7482337e376b730d87c81e73198f8c66e8250b6e20 |

Exact prototypes are experiments, not production candidates. Each copies only the specified branch body into a same-file private helper and replaces the original body by a single return-call; preserved all body lines modulo leading/trailing whitespace (checked linewise), leaving shared resolution/validation and all other branches unchanged. Initial generated bodies needed final return/closing delimiter corrections before compilation. The prototypes intentionally did not pursue final formatting, documentation-attribute relocation or Clippy polish; these would add work and no demonstrated maintainability value. No serialized state format/API changes.

## C06 — config route-get

Boundary at baseline `src/config.rs:3036–3266`: private `run_route_get` takes owned `ResolvedConfig`, `Option<PathBuf>`, user home, role, 11 route fields and JSON flag (16 total). It receives outer resolved config once after `:3035`, not a second merged config resolution. Separate personal-only inheritance observation preserved at `:3085`; linewise parity preserves complexity then risk parsing, context/run validation then confirmed model control, inherit versus escalation branch, effort/capability warning order, JSON/text warnings; nonroute lookup untouched. Public dispatcher remains 23 args and its sole caller remains `src/lib.rs:88`.

| Measure | Before | Disposable extraction |
| --- | ---: | ---: |
| Changed production paths | 0 (baseline) | 1, config.rs only |
| File lines | 3,881 | 3,902 |
| Route branch body (trimmed lines) | 229 | 229, exact same |
| Lexical branch-marker proxy (regex below) | 376 | 376 |
| New private signature / cross-boundary values | 0 | 16 |
| Test sources/selected cases | 4 exact, unchanged | same 4 exact |

Branch-marker proxy counts source lines matching `^\s*(if|else|match|for|while)\b|^\s*\}\s*else\b` (including line-leading closing-brace else). Not formal complexity or token measurement. Helper improves visual dispatcher separation but same file, same branch depth/operations, same test isolation; relocation increases line diff (+250/-229) and introduces a wide private interface. Existing history `git log -L 3036,3266:src/config.rs` at the baseline showed last change #87, four newer config first-parent changes not within that branch (#91/#100/#101/#104); no evidence of recurring route-only maintenance friction. Do not infer absence of future churn.

Each cell below is `cargo +1.100.0 test --locked --test config_and_routing <case> -- --exact` with **1 passed / 0 failed / 0 ignored**, 25 filtered out, rc0. Times are test runner wall duration, not matched benchmark timing.

| Exact case | Base s | Extract s |
| --- | ---: | ---: |
| config_five_layer_precedence_and_sources_json | 0.71 | 0.75 |
| adaptive_routing_tiers_aliases_hosts_risk_floor_fallback_and_honesty | 1.59 | 1.69 |
| invocation_inherit_cli_validation_and_host_capability_fail_closed_checks | 0.05 | 0.05 |
| config_set_comment_preserving_atomic_lf_and_security_rejections | 1.11 | 1.59 |

Direct paired Windows CLI control with identical synthetic home/repo config files: personal native routing with intentionally unknown section (warning), project review bugbot off. Explicit repo/home paths; no actual host execution. Compared rc and SHA-256 of captured stdout/stderr for each pair.

| Control | rc base/extract | Captured stream parity |
| --- | --- | --- |
| reviewer text generic | 0/0 | exact including warning |
| reviewer HIGH cursor JSON | 0/0 | exact including config_warnings |
| reviewer explicit inherit generic JSON | 0/0 | exact including model/effort UNKNOWN, no fallback and capability warning |
| invalid complexity + invalid risk | 1/1 | exact complexity precedence |
| valid medium + invalid risk | 1/1 | exact risk error |
| nonroute models.routing --sources | 0/0 | exact source/result |
| nonroute unknown key | 1/1 | exact diagnostic |
| invalid role | 1/1 | exact diagnostic |

Both config contents unchanged by hash through these read-only controls. Existing exact suite exercises host risk floor, layered overrides, generated agent capability warnings and config-set rejection/preservation. No independent OS-level config/Git call counts measured; static call sequence unchanged in copied body and outer caller. No interleaving injection of mutable config or host model telemetry; no runtime performance inference.

Disposition: retain current config dispatcher; reopen only after observed route-specific change friction and proof that a narrower boundary reduces coupling rather than merely changing location. A new facade, public options change or general ConfigManager is not justified.

## C07 — review-ledger init only

Boundary at baseline `src/guard/ledger.rs:4116–4579`; private `run_ledger_init` receives owned normalized repository/artifact paths and ignored list, base/target, concurrency, pass cap, review independence, behavioral/final status, validated Bugbot scope/id and force (14 args). Shared action/flags/path/owner validation remains `:4070–4114`; only init branch moved. Scope/config validation, existing ledger and force checks, lock acquisition and retry retained in identical body. Snapshot locks before ledger lock, reread with bounded retries `:4145–4188`; path and state checks, per-unit fingerprint data; serialization, coord flush, atomic ledger write then active pointer `:4560–4578`. Locks remain held through publication within helper and released on helper return, as they were through init return before. No change to update or flush implementation. Existing flush may write coordinate files sequentially; neither prototype nor baseline proves a global transaction or rollback guarantee.

| Measure | Before | Disposable extraction |
| --- | ---: | ---: |
| Changed production paths | 0 (baseline) | 1, ledger.rs only |
| File lines | 7,368 | 7,387 |
| Init branch body (trimmed lines) | 462 | 462, exact same |
| Lexical branch-marker proxy (same regex) | 732 | 732 |
| New private signature / cross-boundary values | 0 | 14 |
| Test sources/selected cases | 4 exact, unchanged | same 4 exact |

One extra function, (+481/-462) moved lines, no decrease in branch markers or test dependency. Existing `git log -L 4116,4579:src/guard/ledger.rs` history showed last change #112; later #115/#123/#127 modified other responsibilities, not the init branch. No concrete locality benefit beyond visual dispatcher size.

Each cell uses `cargo +1.100.0 test --locked --test review_convergence_acceptance <case> -- --exact`, **1 passed / 0 failed / 0 ignored**, 58 filtered out, rc0. Timings descriptive only, other workloads ran.

| Exact case | Base s | Extract s |
| --- | ---: | ---: |
| v245_review_target_and_snapshot_identity_a01_to_a08 | 9.02 | 9.12 |
| v245_r03_atomic_dispatch_decisions_concurrency_and_budget_enforcement | 9.38 | 12.19 |
| v29_guidance_behavioral_coverage_and_final_review_gates | 8.22 | 10.80 |
| v295_ledger_full_scope_hash_parity_and_stale_controls | 5.60 | 7.28 |

Direct paired disposable Git fixture: baseline and prototype use same repository and immutable committed target, separate state and run directories. First attempted fixture tracked project config and each init failed identically rc2 with CONFIG_INVALID (tracked project config must be Git-ignored). Fresh fixture with ignored project config then exercised independent init and exact negative controls.

| Control | Base / extract |
| --- | --- |
| Committed XS/LOW init bugbot off, 1 unit, cap5 | both rc0; same resolved snapshot; distinct state root path in output expected |
| Serialized ledger | exact byte equality, no normalization; both SHA-256 3db0cea9640c0de6d4b023224635a2b5e8b1a20a52d3fcf3f6918ace5955c035 |
| Force init attempting to clear SINGLE_AGENT_LIMIT at same base_sha | both rc1 identical diagnostic, ledger hash unchanged for each |
| Invalid Bugbot scope + unsafe ledger path | both rc1, invalid scope diagnostic wins |
| Invalid dispatch ID + unsafe ledger path | both rc1, invalid ID diagnostic wins |
| Unsafe ledger path alone | both rc1, invalid ledger path diagnostic |

Existing exact tests cover snapshot/target identity, stale edits, concurrency/budget, same snapshot reuse/exhaustion, review coverage/final evidence and v2.9.5 same-scope hash parity. Lock and operation sequence source body identical; no process tracing, deterministic lock-interleaving injection, per-stage publication failure injection or filesystem rollback proof. Thus only tested scenarios have observed equivalence, full contract equivalence remains unproven; no performance claim. Intentionally avoid risky unneeded production extract merely to learn lock-failure semantics. If reopening, characterize coord flush vs ledger write vs pointer publication failure state, concurrent snapshot retry/drop order and stable serialization across actual relevant inputs before production change.

Disposition: retain current init transaction independently of C06. A helper with 14 parameters moves a tightly coupled, trust-critical branch rather than reducing responsibility count; no demonstrated extraction-specific benefit. Do not combine with ledger update/flush/cache mutation.

## Conclusion and verification

16/16 exact existing targeted test invocations passed (eight distinct selectors, baseline and each relevant isolated prototype); eight config CLI before/after controls and six ledger scenarios (including initial invalid tracked project config) agreed on selected observable behavior. Both production extractions remain deferred; no promotion. This closes T008 comparison/assessment, not implementation of conditional refactors. Only this report belongs in the version branch; disposable artifacts and logs remain external. No full suite or paid/live provider work, no remote CI. Native released b3 2.9.5 strict context on T008 worktree returned rc0, 13,567 B always-on, zero warnings, runtime tokens UNKNOWN. Decision027's acceptance remains: require material responsibility/coupling/locality gains plus independent characterization, not LOC relocation.
