# T001 historical Linux discrepancy — controlled reconstruction

Historical release commit: `6e0523afe25e037a76e74c4488ae7110a3fdc35f`, tree `7f17c4769daf05bc7867c1771deb1582eaec5e5b`. This is source-only characterization with no source edits, remote mutation, governance mutation, or Codex CLI. Exact old auditor logs/test names unavailable. The external audit published 846 pass / 15 fail, with per-suite totals. We reproduce the aggregate and per-suite counts, not claim the original named identities.

Linux, pinned actual Rust 1.100.0, Git 2.56.1, Node 24.24.0. Every authoritative v3 row used a separate fresh clone and external target directory, isolated home and local Git identity, offline Cargo, no network Git protocol, mock gh, equal-length temp roots, 2 or 4 Rust harness threads. One row of each thread regime could overlap; no timing or performance claim. Source final tracked diffs all empty. Untracked fixture pollution retained in source-status for failed rows, and each subsequent row began clean.

| Root topology | Threads | Pass | Fail | Exit | Raw log SHA-256 |
|---|---:|---:|---:|---:|---|
| Neutral | 2 | 861 | 0 | 0 | `58e653474e403448ef8deccc3ac6aec3ceff4e987ef1edbccb520c99cb7d8d53` |
| Neutral | 4 | 861 | 0 | 0 | `cad4e2cf556d218c372649b5efc09e1e2c264b500b2365a819898678efff3dff` |
| Valid Git ancestor | 2 | 850 | 11 | 101 | `6239dc694c81285ead9941ffc489d889c177e4c802dc74f80a36f934e1b03790` |
| Valid Git ancestor | 4 | 850 | 11 | 101 | `f125d5d6b96b05b52389883a4245db521c4548e659f0583f646f5e85dda2a7c4` |
| Empty placeholder .git | 2 | 846 | 15 | 101 | `f02f27fedeab5469f3fa6474f9d157fb3ea2b13601433509f33b1feb7c5d1a02` |
| Empty placeholder .git | 4 | 846 | 15 | 101 | `06168532611e45ddd626c61287b27ac0977fb10663dc6a254c92fe62e7c643b4` |

All six runs discover and execute the identical 861 suite-qualified test names in 16 suites; zero ignored, measured, or filtered. Valid 2/4 rows have identical failure sets; placeholder 2/4 rows have identical failure sets. Both placeholder rows match the external per-suite totals exactly. Both neutral rows match prior clean release 861/861.

## Reconstructed placeholder 15

- `src/lib.rs::config::tests::resolves_context_config_bounds_and_precedence`
- `src/lib.rs::config::tests::resolves_precedence_and_partial_fallback`
- `src/lib.rs::context::tests::f09_explicit_paths_under_discovery_noise_dirs_retain_ancestor_instructions`
- `src/lib.rs::context::tests::f10_bridge_dedup_only_unambiguous_and_preserves_substantive_instructions`
- `src/lib.rs::context::tests::f12_bridge_dedup_requires_exact_selected_instruction_target`
- `src/lib.rs::context::tests::hierarchical_context_discovers_ancestors_excludes_siblings_and_tags_scopes`
- `src/lib.rs::context::tests::hierarchical_context_rejects_escape_and_keeps_unrelated_docs_skill_free`
- `src/lib.rs::context::tests::hierarchical_context_supports_trailing_slash_dirs_bracket_routes_and_nested_target_src`
- `src/lib.rs::guard::verify::tests::prefilter_reuse_candidate_filters_cheap_metadata_without_git`
- `src/lib.rs::hook::dispatch::tests::before_file_write_enforces_containment_and_linked_worktrees`
- `tests/config_and_routing.rs::v241_config_run_context_fail_closed_capability_prefix_and_help`
- `tests/guard_security_and_behavior.rs::mechanical_symbol_and_prune_safety`
- `tests/native_core_behaviors.rs::core_context_resolve_zero_git_and_noise_boundaries`
- `tests/run_intelligence.rs::s41_v27_resume_recovery_trimming_priority_decisions_unindexed_findings_and_parity`
- `tests/state_home_worktrees.rs::shared_canonical_state_across_worktrees_subdirs_and_namespaces`

13 are fixture-related root-assumption failures. The bare-repository state command and the malformed implicit config-route check are independently reproduced product gaps. Bare direct witness shows that a valid bare root under a valid unrelated normal parent incorrectly shares parent state; under invalid enclosing .git it rejects rather than resolving the bare root. Route witness shows ordinary Git reports malformed enclosing .git as invalid but config route with run-id and namespace returns success. The actual valid Git parent is legitimately recognized; non-Git negative fixture should use neutral ancestry. Mechanical fixture consumes failed command output as a path, creating untracked error-shaped files; it needs fail-fast assertions and isolated roots.

## Valid-parent additional failure names

- `tests/guard_security_and_behavior.rs::verify_run_pre_exec_invalidation_without_post_exec_unchecked_delete`
- `tests/pr_feedback_lifecycle.rs::pr_state_safety_locks_worktrees_and_verify`

Targeted exact repeat controls: each of these two selectors passed 2/2 neutral and 2/2 placeholder, failed 2/2 valid ancestor. Prior-receipt direct witness: neutral/placeholder corrupted nested HEAD causes GIT_ERROR and missing receipt; valid parent causes Git fallback, prior PASS receipt replaced by INPUT_MUTATED (verify-check fails even after HEAD restoration). No false PASS; test needs neutral ancestry for intended corruption branch. PR lifecycle mock non-Git test needs neutral ancestry (no real PR work).

## Separately confirmed F13 intermittent native snapshot correctness defect
Historical guard F13(5b) failed in a preliminary shared-source row and 1/12 fresh targeted repeats; not a consistent six-row topology failure. A direct native 80-iteration local experiment reproduced once (iteration 20): ordinary real-index Git sees docs and contract, native review_files includes docs but delta_files omits docs, native snapshot still has old doc blob. The file timestamps changed within the same second. Fresh copy of exact index bytes loses Git racily-clean semantics; plain copy followed by Git add -u keeps old blob, preserving original index mtime restores correct blob. Native rerun still misses. src/git.rs copies bytes into fresh temporary index without retaining source mtime. This is a product correctness defect, not a fixture-only issue or a performance optimization. See f13-stat-witness/README.md for full witness and minimal correctness hypothesis; no patch implemented in this characterization.

## Historical failed attempts (not authoritative rows)
Initial p4 842/19 included four unrelated test setup failures due missing configured Git identity; corrected shared-source p4 846/15. Preliminary corrected shared-source p2 845/16 was confounded by fixture untracked pollution and intermittent F13 failure. All were retained. The fresh v3 matrix supersedes their aggregate, not their history.

## Evidence
completed-summary-v3.json records per-suite counts, exact discovered/executed name universes and failure sets, and raw SHA-256. Each authoritative v3 row includes environment, exact command, exit, raw log, pre/post identities and status, tracked diff and row SHA manifest. Witness directories retain direct logs and targeted repeats. Original auditor raw named logs remain unavailable. T006 must rerun the same matrix against the immutable corrected candidate; do not reuse historical PASS as candidate proof.

## Exact valid-parent 11-name set
- `src/lib.rs::context::tests::f09_explicit_paths_under_discovery_noise_dirs_retain_ancestor_instructions`
- `src/lib.rs::context::tests::f10_bridge_dedup_only_unambiguous_and_preserves_substantive_instructions`
- `src/lib.rs::context::tests::f12_bridge_dedup_requires_exact_selected_instruction_target`
- `src/lib.rs::context::tests::hierarchical_context_discovers_ancestors_excludes_siblings_and_tags_scopes`
- `src/lib.rs::context::tests::hierarchical_context_rejects_escape_and_keeps_unrelated_docs_skill_free`
- `src/lib.rs::context::tests::hierarchical_context_supports_trailing_slash_dirs_bracket_routes_and_nested_target_src`
- `src/lib.rs::hook::dispatch::tests::before_file_write_enforces_containment_and_linked_worktrees`
- `tests/config_and_routing.rs::v241_config_run_context_fail_closed_capability_prefix_and_help`
- `tests/guard_security_and_behavior.rs::mechanical_symbol_and_prune_safety`
- `tests/guard_security_and_behavior.rs::verify_run_pre_exec_invalidation_without_post_exec_unchecked_delete`
- `tests/pr_feedback_lifecycle.rs::pr_state_safety_locks_worktrees_and_verify`

Overlap: nine names also fail in placeholder; two are valid-parent-only (verify prior receipt and PR mock non-Git tests). The six placeholder-only names are two config unit cases, guard verify prefilter, native core context, S41, and bare state/worktree case.

## Per-suite results and aggregate test time
Each cell is PASS/FAIL/seconds; no ignored, measured, or filtered. The per-suite discovered universe is the sum PASS+FAIL, the complete exact test identities are in completed-summary-v3.json. Time is cargo-reported suite elapsed, not independent wall performance.

| Suite | neutral 2 | neutral 4 | valid 2 | valid 4 | placeholder 2 | placeholder 4 |
|---|---|---|---|---|---|---|
| src/lib.rs | 230/0/14.52 | 230/0/7.40 | 223/7/12.56 | 223/7/8.32 | 220/10/12.03 | 220/10/7.72 |
| src/main.rs | 0/0/0.00 | 0/0/0.00 | 0/0/0.00 | 0/0/0.00 | 0/0/0.00 | 0/0/0.00 |
| tests/adapters_and_hosts.rs | 40/0/1.33 | 40/0/0.65 | 40/0/1.20 | 40/0/0.81 | 40/0/1.38 | 40/0/0.57 |
| tests/bootstrap_lifecycle.rs | 15/0/53.18 | 15/0/29.32 | 15/0/45.38 | 15/0/38.22 | 15/0/44.45 | 15/0/29.46 |
| tests/config_and_routing.rs | 26/0/0.36 | 26/0/0.23 | 25/1/0.54 | 25/1/0.25 | 25/1/0.58 | 25/1/0.27 |
| tests/eval_contracts.rs | 35/0/50.78 | 35/0/48.14 | 35/0/44.10 | 35/0/48.85 | 35/0/45.32 | 35/0/41.78 |
| tests/guard_security_and_behavior.rs | 73/0/12.39 | 73/0/6.82 | 71/2/9.49 | 71/2/6.74 | 72/1/10.68 | 72/1/5.99 |
| tests/hook_integration.rs | 25/0/2.48 | 25/0/1.32 | 25/0/1.43 | 25/0/0.85 | 25/0/1.87 | 25/0/0.84 |
| tests/merge_policy_security.rs | 30/0/14.55 | 30/0/8.22 | 30/0/11.93 | 30/0/8.24 | 30/0/13.30 | 30/0/6.78 |
| tests/native_core_behaviors.rs | 33/0/2.55 | 33/0/1.72 | 33/0/2.34 | 33/0/2.35 | 32/1/2.56 | 32/1/1.66 |
| tests/plan_intelligence.rs | 49/0/1.56 | 49/0/0.76 | 49/0/1.24 | 49/0/0.96 | 49/0/1.33 | 49/0/0.81 |
| tests/pr_feedback_lifecycle.rs | 29/0/17.89 | 29/0/8.88 | 28/1/13.37 | 28/1/8.83 | 29/0/15.26 | 29/0/8.29 |
| tests/review_convergence_acceptance.rs | 73/0/52.01 | 73/0/37.91 | 73/0/49.47 | 73/0/37.94 | 73/0/58.87 | 73/0/33.43 |
| tests/run_intelligence.rs | 185/0/26.90 | 185/0/16.01 | 185/0/26.91 | 185/0/16.40 | 184/1/32.45 | 184/1/13.26 |
| tests/state_home_worktrees.rs | 18/0/5.19 | 18/0/5.26 | 18/0/5.15 | 18/0/5.21 | 17/1/5.21 | 17/1/5.20 |
| Doc-tests | 0/0/0.00 | 0/0/0.00 | 0/0/0.00 | 0/0/0.00 | 0/0/0.00 | 0/0/0.00 |
| Total test seconds | 255.69 | 172.64 | 225.11 | 183.97 | 245.29 | 156.06 |

Actual isolated command: `cargo test --locked --offline --no-fail-fast -- --test-threads=N`. Build jobs=2, incremental disabled, separate target dirs, locale C.UTF-8, actual Git 2.56.1, Node 24.24.0, Cargo and rustc 1.100.0. Toolchain binaries were downloaded as official release archives and archive SHA-256 verified before installation. Full exact per-row environment, including UTC start/end, compiler verbose identity, ancestry and Git status, is preserved in environment.txt. No tests excluded.

## Independent evidence review

The independently reviewed complete historical evidence archive (retained outside the production tree) is 437,312 bytes, SHA-256 `445faa1e200d3cf4e06ceb6621ea6470090570b7b9c04adf0da4f9c79d307757`, with all 100 manifest entries rehashed and all six raw suite-qualified universes counted. The separate F13 causal witness archive SHA-256 is `e7d057ec0196ea646da3fd4acb4e0114c71f60371aa2c73dd98bd6abf887e95b`; independent readback confirmed original index mtime earlier than edited file's same-second timestamp, copied bytes identical, fresh index timestamp incorrectly retaining the old blob, and preservation restoring the actual changed blob. T001 historical characterization is complete; candidate verification and T006 fixture repair remain separate. No published or merge readiness claim follows.
