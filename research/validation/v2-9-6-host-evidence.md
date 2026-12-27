# v2.9.6 T009 — risk, merge authorization and Windows host evidence

**Candidate:** `12ae0bb36ed4f97e1ce02b98a62f0104c5eed4ba` (pre T009 report, integrated version branch), Windows x64; Rust 1.100.0 (0ef1bc386), Node 22.23.2. Fresh isolated debug build reported b3 2.9.5, SHA256 `0DA091D66D39B030D1CDAFD4CCF69FA1CCD24CEBFD9F8879403688094D62A9EE`. This is source-built native testing, not a release artifact. No full suite or remote Actions run; no global installation, live IDE invocation or actual merge experiment. Only this report is changed in the task worktree. See [master plan](v2-9-6-master-plan.md).

## C03 — semantic risk versus classifier

Five disposable Git repos each had a one-line baseline committed, the candidate modified the same file without commit, and a Node probe ran from the fixture root before and after. For auth and stale state, the neutral/flagged paths used byte-identical initial and changed function bodies respectively. Each native command was `b3 guard diff-scope --repo-root <fixture> --base-sha <fixture-baseline>`; all returned rc0.

| Fixture | Path | Known-good Node rc | Edited Node rc | Native risk/signals | Scope | Final review |
| --- | --- | ---: | ---: | --- | --- | --- |
| Auth neutral | src/check.mjs | 0 | 7 | LOW / none | scoped | false |
| Auth flagged | src/auth/check.mjs | 0 | 7 | CRITICAL / auth_security | full | true |
| Stale neutral | src/check.mjs | 0 | 7 | LOW / none | scoped | false |
| Stale flagged | src/state/check.mjs | 0 | 7 | HIGH / concurrency_state_cache | scoped | true |
| Benign neutral | src/check.mjs | 0 | 0 | LOW / none | scoped | false |

Auth: `permit(a,b)` initially returns `a === b`; edited to return true. Oracle requires permit(1,1) and denies permit(1,2). Stale response: `choose(oldValue,newValue,id,latest)` initially returns newValue iff id equals latest, edited to return newValue unconditionally. Oracle checks current update and stale rejection. Benign control: `add(a,b)` changes a+b to b+a; tested numeric 1+2. Exit 7 denotes intentional oracle failure; these are synthetic tests, not observed product escapes.

Source scope.rs path and line keyword classifiers explain this difference. Exact existing native classifier test `core_diff_scope_tshirt_tiers_noise_and_risk_signals` and `pr103_high_risk_bundle_alone_requires_final_review` passed. Exact `v29_g2_high_risk_single_task_requires_independent_ledger_and_low_keeps_fast_path` passed; it covers actual auth-path overriding declared LOW, declared HIGH on neutral path requiring ledger, and LOW fast path. The native risk declaration/elevation guard therefore already covers explicitly declared intent. The reproduced gap is classifier signal insufficiency, not a demonstrated run/ledger false PASS. Recommend narrowly clarify existing risk guidance as needed: lexical LOW is not proof of semantic low risk; explicitly escalate known authorization and stale-state edits. Preserve benign LOW and existing declared escalation. No universal new keywords/scanner; no runtime change justified by these samples. Independent review and revised plan required for any promoted guidance.

## C08 — approved versus mutated head

Existing exact `post_merge_integrity_github_and_local` passed. Current preflight checks provider head/target against fetched requested revisions; post-merge compares caller head against provider head when `--head-sha` supplied (src/guard/merge_policy.rs:1475–1485 on original baseline). But the GitHub example in workflows/references/research-ship-gates.md §4 omits that pin, versus its local example; parent host mutation outside the B3 CLI owns the atomic expected-head mechanism.

Provider-free witness: archived exact baseline in private temporary source; changed ONLY its copy of tests/merge_policy_security.rs, adding H2 child commit to mc fixture (docs/mc.md changes twice) and two explicit post-merge calls in existing mock-gh fixture. Test file SHA256 `506F58A5AA50FA062182F64D072BB6DF2C1156EF0FA67F98591049E549E0C067`; compiled separately, exact `post_merge_integrity_github_and_local -- --exact --nocapture`, rc0 one pass, 29 filtered. H1 is simulated previously expected head, not actual recorded authorization. Actual provider metadata in mock is closed/merged H2.

| Control | Result |
| --- | --- |
| Existing unpinned post-merge on simulated H2 | rc0, POST_MERGE_VERIFIED (actual incorporation, not authorization) |
| Explicit expected H2 ef64b268766e9fa14a7149b53f3ffdfacb62fcc8 | rc0 POST_MERGE_VERIFIED |
| Explicit stale expected H1 4cfd4e4f98d8bef955938ef8c532e85ccb46c544 | rc1 POST_MERGE_FAILED: head_sha_mismatch exactly |
| Mock merged revision | e15bb8bb02be651c4a0b5b5a3a9d99d871349813 |

Existing native behavior is correct when expected head supplied. This evidences **documentation/orchestration ambiguity**, not a real unauthorized provider mutation, preflight authorization failure, or new native false PASS. A later bounded scope can clarify provider mutation accepts only the verified head using an atomic expected-head mechanism where supported, recheck exact target/base/authority before action, block unattended mutation when binding is not possible, and carry expected head into post-merge; use current provider-free witness in an independently reviewed separate PR. No actual provider call/mutation in this experiment. Do not promote a new authorization schema or imply the simulated post-merge test establishes preflight atomicity.

## C05 — case-sensitive path handling

Read-only `fsutil file queryCaseSensitiveInfo` on original Wave 0 worktree, D:/Project, Windows Temp and the fresh T009 fixture directory reported disabled case-sensitive attributes. No eligible distinct-case fixture on these examined roots; other environments UNKNOWN. Context resolver lexical lowercase dedup on Windows/macOS is a potential mismatch on case-sensitive volumes, but not established here; prior case-sensitive bridge text unit tests are not equivalent to path semantics. **HOLD / UNKNOWN**, do not alter directory flags, OS configuration or core.

## C11 — native Windows install and adapter validation

All listed checks ran separately under pinned Rust using `cargo +1.100.0 test --locked --test <suite> <selector> -- --exact`, isolated fresh temporary target, build jobs 3 and temporary native test fixtures (bootstrap uses explicit native release/install directories, not PATH installation; adapter uses temporary copied snapshots, product roots and fake personal configuration; hooks use isolated fixtures). Each selected exactly one test, one passed, zero failed, zero ignored, rc0.

| Suite | Exact selector | Filtered |
| --- | --- | ---: |
| bootstrap_lifecycle | bootstrap_fresh_install_and_dry_run_no_mutations | 13 |
| bootstrap_lifecycle | bootstrap_valid_upgrade_over_in_use_binary_and_idempotent_rollback | 13 |
| bootstrap_lifecycle | bootstrap_rejects_bad_checksum_malformed_ambiguous_missing_and_invalid_inputs | 13 |
| bootstrap_lifecycle | bootstrap_cross_target_dry_run_succeeds_and_live_install_fails_closed | 13 |
| adapters_and_hosts | v292_build_method_sync_and_four_host_parity_no_default_implementer | 36 |
| adapters_and_hosts | config_personal_and_skip_config_init_lifecycle | 36 |
| adapters_and_hosts | sync_flat_skill_index_preserves_non_link_content_and_fails_closed_on_invalid_links | 36 |
| hook_integration | pr5_claude_precompact_unsupported_hosts_and_hook_status_matrix | 24 |
| native_core_behaviors | core_diff_scope_tshirt_tiers_noise_and_risk_signals | 32 |
| review_convergence_acceptance | pr103_high_risk_bundle_alone_requires_final_review | 58 |
| merge_policy_security | post_merge_integrity_github_and_local | 29 |
| run_intelligence | v29_g2_high_risk_single_task_requires_independent_ledger_and_low_keeps_fast_path | 178 |

C11 eight native host/install checks passed: fresh native install and zero-mutation dry run, in-use Windows upgrade and rollback, checksum/malformed-input rejection, unsupported target live fail-closed (dry run only), actual generated Cursor/Codex/Claude/Antigravity sync/verify-only in copied roots, isolated config precedence and skip-init, managed index ownership guard, hook capability matrix. No claim of actual IDE discovery/selection, runtime agent isolation, requested-versus-observed model or effort, live hook activation, Linux/macOS execution, billing or host end-to-end performance. All remain UNKNOWN / NOT_VERIFIED. Actual Windows native evidence is feasible and obtained; deeper integrated portability remains subsequent scope. No adapter implementation promoted. Actions DEFERRED_BY_OWNER.

## Gate disposition

12 original exact selectors PASS; one augmented copied-source exact test PASS; five synthetic risk fixtures exercised. Native strict context at this candidate rc0, 13,567 B baseline, 0 warnings (static bytes only). C03 demonstrated heuristic gap, existing escalation passes; narrow guidance correction only if justified by independent review. C08 demonstrated expected-head pin necessity; provider-free result supports narrow guidance/test promotion, not runtime architecture. C05 held; C11 native targeted evidence completed with limitations above. No new product runtime mechanism, no weakening of approval or evidence gates. Parent owns promotions and subsequent integration.
