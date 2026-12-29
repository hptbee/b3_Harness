# T006 — fixture isolation and trustworthy prune artifacts

Scope: [Master Plan](v2-9-8-master-plan.md) T006, after T001–T005 integration at `06bbb3c989f17ba787ef8284950a81a9ebaab8d1`, tree `5ae0e158d643427d42b3c424e671db89dc62a994`. This is an author-side fixture-only correction. Final integrated Linux/Windows native validation, independent review, and release governance are distinct gates.

## Root causes and boundaries

The [T001 historical reconstruction](v2-9-8-t001-linux-discrepancy.md) executed exactly 861 suite-qualified tests on each of six Linux rows. Neutral roots passed 861/861; valid Git ancestry passed 850/861; malformed empty .git ancestry passed 846/861. Both thread counts reproduced the corresponding sets. Those are reconstructed identities, not the unavailable auditor's original named failures.

The 13 fixture-related failures share one environmental assumption: test-created directories intended never to be part of a Git repository inherit the runner's temporary parent. Correctly recognized enclosing Git roots change their identity; a malformed closest marker correctly rejects the request. Separate product defects were corrected upstream (F01/F02 and F13; malformed implicit run-context in T002 AC4); the remaining actual nested bare and malformed topology witnesses stay on original roots. T006 neither relaxes those checks nor alters production runtime.

- Two config precedence fixtures: only their nonrepo roots now use the opt-in neutral guard.
- Six hierarchy/path/bridge context unit fixtures: relocate only the six historical nonrepo positives. Explicit synthetic Git and malformed controls retain their prior root.
- Verify prefilter: neutral repo and an existing RAII state override guard, preventing thread-local state override leakage.
- Hook write containment: neutral shared parent for root and three siblings, preserving actual synthetic gitdir/backlink/spoof and all denial assertions.
- v241 route: preserve true outside-Git negative via a neutral fixture independently of the T002 AC4 product fix (explicit root, normal/inherit and invalid topology test code remains unchanged).
- Mechanical/symbol/prune: real Git mechanical/symbol setup unchanged; only nonrepo prune fixtures and decoys use neutral parent. Every new-run and resolve-run asserts success and exact timestamp/slug identity; resolved path must be an existing absolute non-reparse directory, with canonical containment under known state root and exact repo-key/ship/runs/id shape before a write or deletion. No failed-output text interpreted as a path. The synthetic seed run for the runs-directory junction follows the same checked path. Preserve prune counts, junction/sentinel and active-run checks.
- Core context: only the intentionally nonrepo zero-Git monorepo moves; genuine nested synthetic Git and malformed instruction controls stay on original roots.
- S41: only the zero-artifact short-task root moves. Real RunHarness and adaptive packet-length/budget/priority assertions remain unchanged.
- Valid-parent-only cases: explicit PR mock nonrepo root uses neutral allocation, with all other mock PR cases unchanged. The deliberately corrupted inner HEAD receipt fixture uses neutral ancestry to preserve the intended GIT_ERROR branch and prior-receipt invalidation. T001 documented that a valid enclosing parent legitimately yields INPUT_MUTATED and failed receipt, not a false PASS; that evidence remains historical rather than reclassified.

## Test-only allocation and controls

Existing independent unit/integration support modules get the same small opt-in algorithm (no Cargo dependency, runtime helper, environment mutation, or default TempDirGuard behavior change). Examine configured temp first; reject reparse/unsafe path steps, require actual canonical local directory and inspect all canonical ancestors for any .git marker (including file/placeholder) or bare metadata shape. Unknown .git metadata fails closed. Bounded OS-local alternate roots: /tmp and /var/tmp on Unix, physical /private/tmp and /private/var/tmp on macOS, LOCALAPPDATA/Temp and SystemRoot/Temp on Windows. If no verified neutral base exists, fail explicitly; if a verified base cannot be written, fail explicitly rather than silently weakening isolation. Unique directory creation is non-destructive; guards clean only their allocated fixture roots. Each allocation emits its selected fixture path when output is captured.

Two new registered tests: guard::test_support::assert_neutral_fixture_allocator (unit) and v298_prune_fixture_paths_reject_invalid_command_output (integration). The existing core-context integration selector also calls integration allocator controls, so no helper test is registered in every binary. Allocator tests retain configured neutral choice; malformed, valid-shaped Git and bare-shaped ancestry reject and choose alternate or return None; absent and directory-link candidates reject. Prune helper controls reject nonzero status/error text, relative error-shaped output, absolute outside-state path, wrong run leaf and linked alias, while preserving existing directory contents. Actual genuine and malformed parent matrix fixtures still execute under original process temp roots; only explicit nonrepo fixture allocation is relocated.

## Local Windows targeted evidence

Windows x64, Rust 1.100.0 locked/offline, actual Git, external isolated Cargo target and process-only HOME/profile. Three disposable temp roots: neutral, actual git init parent, empty .git placeholder parent. All selected tests use two harness threads and nocapture, with native MSVC and SDK explicitly selected. The commands are `cargo +1.100.0 test --locked --offline <target> <filter> -- --nocapture --test-threads=2`. No hosted workflow or live IDE execution.

| Target and selector | Passed per row | Placeholder SHA-256 | Valid SHA-256 | Neutral SHA-256 |
|---|---:|---|---|---|
| `--lib assert_neutral_fixture_allocator` | 1 | `BEF0AB6C6B79AB3F159310A03DC89B32C05D75A97CC6E9611A16EA3EC93CCEA1` | `19CA28B88B9ADD626AAFF9910A11F4BB8BF324BB0A3D913F523418601D145BD2` | `63C835DE3728429FAAF1095A19A9854210929910036473E1CEC95A885A699E8D` |
| `--lib config::tests` | 5 | `2B47F855B7D65E791C6020724F9B95DFFE6CEA0306878C496E8BC37B59B8CFB3` | `4BFA4BEDD1AA799B128C8EDD1982ACA5C73D39BC8664ABDE8A6129257B47BE08` | `87543E8D56D167166E63A945936F970D8493B81C9141A6959638FA073342303D` |
| `--lib context::tests` | 15 | `85296E02DBA8D4731538FEBBC974688F8F57BFB509562FBE392E7635245F284B` | `37260684A67B072FA60222AEA3197675BB1452D86305F48928612439B62091AF` | `30DF3095852607292079C5AA48E73AFEFC89B6D98B6D2679F27E2EEA5AD3D94F` |
| `--lib prefilter_reuse_candidate_filters_cheap_metadata_without_git` | 1 | `E709E4AC2D4828736F1D2D69742F671E97E83D4C002E59C26544474C0BE0CF20` | `2CB7906DE7E1795170003ABF607E853E36C5B854EC452328C11AB5CA6F2B2D75` | `5A28C63B652B503B52B8C3E26CC5DD5B5A458520CA1B3CC6347119ACDC5E0BBB` |
| `--lib before_file_write_enforces_containment_and_linked_worktrees` | 1 | `A35BB88ECA10CB3FC01A741447A7771AFFFCBE63AD5A93F4A0A086BAD026CDB7` | `6601CF1426BBD65A9EC3B18D030F25697E85D4992DE43E7631912D2B5C03F37D` | `96E65061FDBF5ECB3E0AA0CE630FBBB83852B13426BCAC84C8D7E6418F004EF5` |
| `--test config_and_routing v241_config_run_context_fail_closed_capability_prefix_and_help` | 1 | `2394FDFB3243AED6C447093DF6FC10046EE3F6DB754D6E6C884DF5DF9AE6D997` | `7DEACCE180E00E723D3A28ADCCED691E2F2B1D7FD5686A68E39FF4DD8697861B` | `76885C3EF1D8D9ED373E18C592972A7CF7C6A7B8F20F2681400BD2EF42E04309` |
| `--test guard_security_and_behavior mechanical_symbol_and_prune_safety` | 1 | `735A184C20F5946A260B1518832C244FF088F59B9E2D0793C588118CB57B0184` | `13C80CE37755CE7B8E14B4AF7FEDAC1AB56B3FFCEC85C7BC682EA72CD8EC7F6A` | `D28FE0CE48733EDAD6A8DB2097764A7390DD2CFF5543D71598445E96FAA8DE49` |
| `--test guard_security_and_behavior v298_prune_fixture_paths_reject_invalid_command_output` | 1 | `D27755C8790134A5B7D6885CA4B57FDFB3554CB879D70D935EC96C108EFB646C` | `F6B6A92B0555A64482AFF5D72FCD3B84D7C77994B525FC9112EEAA664F540F96` | `19B0467787F846404516CB1AE55BD1A6D872E9A672A81CCF6B68745E71C61A7F` |
| `--test guard_security_and_behavior verify_run_pre_exec_invalidation_without_post_exec_unchecked_delete` | 1 | `BB4876AB4B1AA217DE4C524F281EB93A51B6A29A0822248C758C307598605F17` | `FA641B707581BCF7C9CC0AC3C78ABF8A0E8E3EEA13F8F66D4FFA4DEE3BEBE8A3` | `C4AA114463ABE4B06593EDBC15B80ECD5A871950F189405DA471C97C1DBEBE61` |
| `--test native_core_behaviors core_context_resolve_zero_git_and_noise_boundaries` | 1 | `4C43ADE6F62B350C1521B22E3D86AA9AA55A3269FEBD641BD3F6ED25C25DB09F` | `64E078665C0237ABEC143AB62554B1314CC5BACDA418B56BFFA472C1B0E700FB` | `257A32CB64E4D23ED7B9C8A0B37E9E01D0F82C844E432424E273BA4B32123A55` |
| `--test pr_feedback_lifecycle pr_state_safety_locks_worktrees_and_verify` | 1 | `B74FE0B3DC588D7986E4F5525CBEC0A24E730BE723BF2663DFA7E8CFB20CA0DE` | `5D5B13F293D54392F9B383612287ED11B482A9DDCA14F19341871AA9D903EB47` | `14200FA40CE6120CC6CC773F41D3349CAC4D2CEBAFDC13CF0B45458307B68490` |
| `--test run_intelligence s41_v27_resume_recovery_trimming_priority_decisions_unindexed_findings_and_parity` | 1 | `19F69C7465F84446FA478431EADFE743765571B18F937EA6B68E1DEE5AD60B94` | `1B7CF1D2943E9C14975D9DEA1DA1E6640D97AA12B442F6253BCA336C4385DF0A` | `8C8D672EF8F78727090DD3CBC75CADA355FA1BB234D34BDD5AB25FAC04424A42` |

Actual named selector executions: 30/30 passed per row, 90/90 total, identical suite-qualified named universe, zero failures/ignored/measured in the accepted targeted rows. Intentional selector filtering is recorded individually, not represented as a full suite. Two registrations added; all historical names retained.

Named identities (target group :: actual native test):

- `allocator::guard::test_support::assert_neutral_fixture_allocator`
- `config-unit::config::tests::adaptive_routing_and_bounded_escalation`
- `config-unit::config::tests::project_config_tracking_check_scopes_to_target_pathspec`
- `config-unit::config::tests::resolves_context_config_bounds_and_precedence`
- `config-unit::config::tests::resolves_precedence_and_partial_fallback`
- `config-unit::config::tests::v298_config_mutation_guard_owns_only_its_token_and_deduplicates_directory`
- `config-v241::v241_config_run_context_fail_closed_capability_prefix_and_help`
- `context-core::core_context_resolve_zero_git_and_noise_boundaries`
- `context-unit::context::tests::aggregate_always_on_cap_failure_fails_strict`
- `context-unit::context::tests::d1_d3_bridge_case_sensitivity_and_nested_new_repo_root_paths`
- `context-unit::context::tests::f09_explicit_paths_under_discovery_noise_dirs_retain_ancestor_instructions`
- `context-unit::context::tests::f10_bridge_dedup_only_unambiguous_and_preserves_substantive_instructions`
- `context-unit::context::tests::f12_bridge_dedup_requires_exact_selected_instruction_target`
- `context-unit::context::tests::hierarchical_context_discovers_ancestors_excludes_siblings_and_tags_scopes`
- `context-unit::context::tests::hierarchical_context_rejects_escape_and_keeps_unrelated_docs_skill_free`
- `context-unit::context::tests::hierarchical_context_supports_trailing_slash_dirs_bracket_routes_and_nested_target_src`
- `context-unit::context::tests::ia14_suggest_skills_covers_nodejs_concurrency_and_observability`
- `context-unit::context::tests::malformed_or_missing_skill_frontmatter_warns_and_fails_strict`
- `context-unit::context::tests::missing_required_file_and_dir_warn_and_fail_strict`
- `context-unit::context::tests::nested_subdir_root_discovery_host_precedence_and_fail_closed_instructions`
- `context-unit::context::tests::phase_l_f01_context_resolution_cache_replays_dir_errors_across_units`
- `context-unit::context::tests::v27_instructions_fingerprint_memoized_resolution_and_override_detection`
- `context-unit::context::tests::valid_layout_reports_telemetry_scope_and_passes_strict`
- `hook-unit::hook::dispatch::tests::before_file_write_enforces_containment_and_linked_worktrees`
- `pr-non-git::pr_state_safety_locks_worktrees_and_verify`
- `prune-path::v298_prune_fixture_paths_reject_invalid_command_output`
- `prune::mechanical_symbol_and_prune_safety`
- `s41::s41_v27_resume_recovery_trimming_priority_decisions_unindexed_findings_and_parity`
- `verify-corrupt::verify_run_pre_exec_invalidation_without_post_exec_unchecked_delete`
- `verify-unit::guard::verify::tests::prefilter_reuse_candidate_filters_cheap_metadata_without_git`

### Historical local setup attempts

The fresh toolchain setup first failed to find link.exe; explicit installed MSVC/SDK environment corrected it before test execution. Transcript excerpt is separately labelled. Each initial hook run failed with STATE_CONFIG_INVALID: invalid B3_STATE_DIR because the process environment clearance left an empty value; actual removal and verified absence (source unchanged) produced the three successful hook rerun logs cited above. Other groups passed on their original invocation. Failed setup is retained; not counted as a product failure or silently dropped.

Formatting and all-target Clippy with warnings denied both exited 0. Raw identities: fmt.log 67C9880BFB24FC0F6CDBCAAD8D0B1801B444D21B25BEB5291B9C2C8D0E89B633; clippy.log 4D7703AD4E6407EA074399C3E209C766823752715E9AE4A52CF545352ADD4E47.

Raw evidence manifest: 43 entries; SHA-256 `2BFFB8BF29F84A412098ADD781B2B991E7DDD803655ED120B0401900D5FAA00A`. The separate targeted-summary JSON contains command target/filter, exact executed test names, counts, status and raw-log hashes. Raw logs and isolated temp roots are outside tracked source. Local result is scoped only; the six-row exact integrated Linux matrix and all final verification remain REQUIRED. macOS actual execution remains NOT_VERIFIED; no publication or merge readiness assertion.

## Independent review correction: bind the actual repository state root

The first T006 helper verified the shared state's four-component relative shape and expected run ID, but could accept an existing sibling repository key with the same run ID. Reproduced against exact predecessor 162835898fcf695902fd5b4bcb52743e7b37119b with only the added negative assertion in the disposable test: RC101, 0P/1F, `wrong sibling repository accepted`, raw log SHA-256 3281CF18DD32CA6004213926AD5BBA41FA3CD24D7B95A4489669E5BC9DAAAA6C. The tests-only predecessor diff is retained. This is a fixture safety issue, not a production runtime change.

Each of the three disposable prune repositories now uses its own dedicated state base under the already-neutral fixture parent, passed only to its child new-run, resolve-run and prune calls, without mutating the parent environment. Check that the base is an absolute plain directory, canonicalize it, and obtain exactly one real repository directory after a successful native new-run (not from the resolve-run output). Require a canonical direct child of the base, non-reparse directory, expected simple fixture repository-name prefix and 16-hex native identity suffix. Then verify the resolved run is a canonical descendant of that specific repository state root at exactly ship/runs/expected-id. A sibling repository with the identical run ID is explicitly rejected and its content remains untouched. Existing malformed output, symlink/junction, outside-state, wrong-ID and positive controls remain unchanged in substance. This test's purpose is prune lifecycle and path ownership, not default base resolution; other default-state tests are unchanged. The first 90/90 targeted results above are historical intermediate evidence; the affected exact selectors are rerun below.
Final exact native targeted command: cargo +1.100.0 test --locked --offline --test guard_security_and_behavior <selector> -- --exact --nocapture --test-threads=2, same three ancestry rows. Every selector is 1P/0F/0 ignored/0 measured/71 intentionally filtered, total 9/9 PASS. An intermediate first correction also passed all nine selectors; those raw logs are historical. Final source includes explicit canonical direct-child comparison.

| Exact selector | Placeholder SHA-256 | Valid SHA-256 | Neutral SHA-256 |
|---|---|---|---|
| `mechanical_symbol_and_prune_safety` | `C657E6ED75EC3F37C07DF751CA7E88F74034DC039EB731A17536DDDC405EC5EF` | `1B020D525CEF9AA653391D8AF90A32FA8B8AA9CF059A64466B088A45AEFE021A` | `B5B658639FCE05053CAB9661965AF970871262E9291DCC813F103F5CD8DC5085` |
| `v298_prune_fixture_paths_reject_invalid_command_output` | `0159A3E3E30E5C6D779F03D4C270D146B9010643931BBA2EF2CAB53B2EE6D534` | `717DC2FEB1579051322BCB352042FB70CD08110B8A5FED4D04F6F6D78FC2FF17` | `D79BC48ADCECD9A925D6DF2A27F624EB804C8ECAA2715F6F2E3D2CF3C8676ECE` |
| `verify_run_pre_exec_invalidation_without_post_exec_unchecked_delete` | `516BE8789A65672A081E5F6CD5011E16878DA6C473B40184B9A33D7264A31755` | `1447A4D0FAA0EFC6F96DC3A52B94B6F3E9BC9457AB3CFEC6317C1546431564C2` | `748F12B09AA8B684D0616A21AC09A25270836AB702E53BDF01ABE72600892EF1` |

Final formatting RC0 hash 67C9880BFB24FC0F6CDBCAAD8D0B1801B444D21B25BEB5291B9C2C8D0E89B633; all-target Clippy -D warnings RC0 hash 8FDD09C2D19D6C16A33479619D335C5ECB55093339E2F88A20AEA1A9F69B9208.

Follow-up evidence manifest: 25 entries, SHA-256 `1363B9E1FB04B9417722E2D359288B69AB70F0DE094DA88576A77A358F1ED4C8`. Original 43-entry evidence manifest is unchanged (`2BFFB8BF29F84A412098ADD781B2B991E7DDD803655ED120B0401900D5FAA00A`). Exact final six-row integrated matrix still required.

## Linux staged matrix and post-AC5 affected revalidation (plan v7)

The exact fixture candidate `79e58c2f2f5fadf6c4650366a1293f65bca5efb7` (tree `97075f5f9302acc9030d25bcd4f9edd4f20d777e`) ran all six independently isolated native full-suite rows with pinned Rust/Cargo 1.100.0, Git 2.56.1 and Node 24.24.0, using `cargo +1.100.0 test --locked --offline --no-fail-fast -- --test-threads={2,4}`. All source statuses and tracked diffs were empty. All sixteen suite summaries, 878 unique suite-qualified identities per row, and zero failed/ignored/measured/filtered tests were independently checked. All 861 historical names were retained, 17 new tests executed, and all 17 reconstructed historical failure identities passed every row.

| Temp ancestry | Threads | Pass/fail | Raw SHA-256 |
|---|---:|---:|---|
| Neutral | 2 | 878/0 | `75b956b2358a98c73907e016b05a88420007f41ce56bf26e85053cebb3b79528` |
| Neutral | 4 | 878/0 | `8d050b025088b7b8c68b2ee9d9ead94d389da59fa33ea4906af6ce1db2a5078d` |
| Valid Git ancestor | 2 | 878/0 | `707cb130365f328f4f739e797389b144e10ff31acc5a4415d9f57ad9f4c447a4` |
| Valid Git ancestor | 4 | 878/0 | `581136b05e3bf597bdec26d184a033ae563da4803394a2a0538f7cc838588ce8` |
| Malformed placeholder | 2 | 878/0 | `0df0d74c3dfbbb63b79e5cc31e5666924dcab9761e7591d4e0849ba4235e7c4d` |
| Malformed placeholder | 4 | 878/0 | `262c8af1b1c975168a4da233b678b2f90e5db5cc9240e43b97dee76c2f85f239` |

Full matrix archive SHA-256 `7582c74e18afca3bdf2ddfb63f6e7662fad5ad299ab4cfd029bb9d0a0bed6846`; independently validated 44/44 outer and 36/36 nested manifest entries, report SHA-256 `b971ad05598e0de75d31d382c6b5ee364b6a8525d6f73d9f6ddad75c12d85f9f`. These are historical stage results, not fresh full-suite evidence for the subsequent source revision.

T002 AC5 was then corrected on exact `428ce3f530df11df3e8ff5e7128a6a5a927b0a89` (tree `79ff16dfe29bcfae6bcd885a173ab359e86e0e16`). Independently compared 14 fixture-related Git blobs: 12 unchanged; only `src/config.rs` (+24/-1 AC5 helper) and `tests/config_and_routing.rs` (+61/-0 additive AC5 regression) changed, in addition to two documentation paths. Six new focused rows (same three ancestries and both 2/4 thread settings) executed 101/101 selected tests each, 606 actual executions across 54 commands all RC0: full config integration 32, config library 5, full adapters 41, matched guard integration 4, library 12, native core 1, PR 2, run 1, state 3. All 17 historical failure controls, AC5, F13, bare/adverse and adapter controls passed. The 788 harness filters per row are intentional for the focused command groups, with zero failed/ignored/measured. All sources were clean. Focused archive SHA-256 `05031f165d3083b2fe6bd57411e27b87a551e012ca909fdaea6a00e8cbf20421`, report SHA-256 `46b9ef1060d6bb6b873ae927063eed5dc7b7eca0a3bb5be09447e6d7bb4a39a8`; independent audit verified 312/312 outer and 300/300 nested manifest entries and identical names across the six rows.

Disposition: stage T006 accepted under AC6 with exact original six full rows plus fresh affected verification, no runtime relaxation or stale-as-current assertion. T009 must still rerun all six full rows and applicable final gates on the final immutable SHA/tree; this report does not assert final readiness.
