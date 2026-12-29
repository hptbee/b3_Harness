# v2.9.9 T004 — Test execution profile and bounded fixture opportunities

**Disposition:** CHARACTERIZE; one safe but insignificant setup simplification DEFERRED, bounded parallelism CONDITIONAL. No test/source/workflow changes in this task. No performance improvement is claimed. T010 owns any candidate-specific optimization and its independent acceptance.

## Scope, authority and timing

Published baseline: 97b3ad1afb6527fdb4062861bf77936067d4a997, tree 4a8fee5cda84d14f1e3e13ed4e056d3c7dd05f6a; checked actual Git HEAD/tree and clean detached baseline checkout. T004 planning branch starts at Master Plan v3 (98837b5). Inspect frozen baseline sources rather than later implementation work. Historical timing and evidence identities: [T002 execution baseline](v2-9-9-t002-execution-baseline.md).

The exact post-merge Windows native raw log (SHA-256 `E3276688E6042E6403F5860E3FE2691FD137D080250579BD254F4562DD3A85DD`) records 869/869 native test cases, 0 failures/ignored/filtered/measured; 16 suites; a single full release proof. The runner set Rust 1.100.0, `RUST_TEST_THREADS=2`, Cargo build jobs=2 and incremental=0. This Windows host reports 20 logical processors. Those settings do not prove higher concurrency is safe or faster. The suite-level elapsed subtotal is 2306.59 s (within the serial suite execution); full proof wall time is 2468.981 s; sum of recorded gate elapsed values is 2709.879 s. None is aggregate CPU time.

| Ranked hotspot | Exact postmerge Windows suite elapsed | Linux postmerge observation | Primary investigation |
| --- | ---: | ---: | --- |
| run_intelligence | 625.88 s / 180 tests | 11.71 s | Real guard process/fixture setup, state/run isolation, deterministic concurrency |
| review_convergence_acceptance | 611.69 s / 73 | 28.28 s | Real Git and ledger/verification calls; preserve charges, receipts and negative controls |
| merge_policy_security | 218.82 s / 30 | See T002 | Git-heavy exact identity/merge evidence; no source change authorized here |
| library unit tests | 204.10 s / 235 | See T002 | Bounded profile by actual selectors; do not alter required assertion semantics |
| guard_security_and_behavior | 159.98 s / 72 | See T002 | Existing immutable seed, direct fresh fixtures, subprocess/timeout/error controls |
| pr_feedback_lifecycle | 121.90 s / 30 | 15.00 s | Isolated mock gh via Node; retain pagination, failure and exact mutation controls |
| eval_contracts | 77.60 s / 35 | 46.69 s | Current command/role/context/eval contracts; avoid duplicate *equivalent* proof only |
| bootstrap_lifecycle | 59.23 s / 14 | 27.24 s | Actual platform child behavior, packaging checks, timeout/termination controls |
| state_home_worktrees | 25.85 s / 21 | See T002 | Fresh Git worktrees, identity and state boundaries |
| config_and_routing | 18.00 s / 34 | See T002 | Configuration writer contention and ancestry; preserve concurrency tests |

Windows run + review total 1237.57 s (53.65% of suite subtotal). Linux eval/review/bootstrap total 102.21 s (58.9% of 173.53 s suite subtotal). Cross-host numbers are descriptive only, not causal comparisons. In T002, historical duplicated direct/full Windows proof dominated total wall; canonical equivalent execution ownership and receipt reliability therefore remain higher priorities than micro-optimizing fixture setup. These mechanisms belong to T005/T008/T009, not T004. Historical six-row Linux matrix was an ancestry remediation witness, not an instruction to rerun all rows indiscriminately.

## Frozen source characterization

Inspected baseline `tests/config_and_routing.rs`, `tests/pr_feedback_lifecycle.rs`, `tests/review_convergence_acceptance.rs`, `tests/run_intelligence.rs`, `tests/guard_security_and_behavior.rs`, `tests/eval_contracts.rs`, `tests/bootstrap_lifecycle.rs`, `tests/state_home_worktrees.rs` and `tests/common/mod.rs`. The following are static lexical call-site counts (including helpers; not executed-call frequencies; aliases and transitive calls not captured), counted by matching literal function tokens in exact frozen file text.

| Suite | run_b3* | git_in | TempDirGuard::new(_non_git) | Command::new | seeded clone | init_fresh_git_repo |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| config_and_routing | 1 | 27 | 34 | 0 | 22 | 0 |
| pr_feedback_lifecycle | 17 | 27 | 4 | 2 | 3 | 0 |
| review_convergence_acceptance | 4 | 425 | 17 | 1 | 0 | 0 |
| run_intelligence | 24 | 87 | 3 | 4 | 5 | 0 |
| guard_security_and_behavior | 513 | 345 | 63 | 4 | 44 | 28 |
| eval_contracts | 5 | 8 | 6 | 26 | 0 | 0 |
| bootstrap_lifecycle | 0 | 0 | 46 | 13 | 0 | 0 |
| state_home_worktrees | 143 | 95 | 18 | 0 | 0 | 10 |

Additional lexical call sites: `RunHarness::new(` 188, review `run_in_repo(` 377, `run_in_repo_with_extra_env(` 26 (T002); review uses `init_git_repo` wrapper to clone the shared seed. Source inspection alone cannot separate Git CPU, process startup/wait, fixture disk copy, lock duration, and idle time.

Current common helper already uses a per-process `OnceLock` immutable Git seed, copies independent repositories (skips symlinks/reparse points), unique PID/sequence temporary directories and state identity cache with active-run existence checks. Fresh Git initialization is intentionally retained where testing actual topology/metadata. Do not add mutable shared fixture repositories, global caching or skipped Git assertions. Existing fixed waits: 250 ms in-use bootstrap binary witness; 30 s hanging child intentionally used to test actual timeout and termination; bounded 50 ms child-death polling; 10/200 ms config contention coordination; bounded 25 ms guard and 20 ms run waits; Linux copied-executable spawn retry is limited to exact ETXTBSY with capped delays. No observed evidence justifies shortening them. Preserve expected negative exit codes, child ownership and no production state writes.

Separate costs already observed: Windows release build 168.573 s and discovery 41.198 s in the postmerge runner; historical Node 22/24 ~63.556/62.224 s Windows and 43/47 s Linux (distinct supported runtime coverage); Linux e6b24bb packaging lifecycle ~2–3 s. Process startup, fixture setup/copy and lock wait are not independently attributable from historical full logs. Keep UNKNOWN rather than assigning unexplained elapsed time to a source hypothesis.

## Focused experiment 1: one redundant fixture resolve operation

A small native characterization was run with the exact baseline debug executable (SHA-256 `23B4D295B7ADCA785A9B909B534A0502D2EB442DF9E22C5C26FC93D6E477E3B7`, pinned 1.100.0 build from 97b3ad1 proof). Twelve independent fresh roots, each private copy of a disposable real Git repo and empty state directory; alternate ship/research-ship, no actual campaign state or shared mutable directories. One initial Git seed, not a timed Git clone comparison. The seed creation emitted normal Windows CRLF conversion warnings; this is a minimal native setup specimen, not a full parity trial of actual Rust fixture topology. Each sample used `b3 guard new-run --repo-root <repo> --slug run --namespace <ns>` and then `b3 guard resolve-run --repo-root <repo> --run-id <id> --namespace <ns>`, with explicit fixture B3_HOME, personal config and state. Compare the exact returned run path to a local read of the fresh state directory's sole child + namespace/runs/id, require existence and reject reparse at the final directory. 12/12 path parity; CLI commands all RC0. This local discovery specimen does not reproduce every native resolve safety check and has no replacement authority.

Wall time in ms, PowerShell stopwatch, same executable in each trial (first row includes cold shell/JIT overhead; subsequent warm process launches, no compile in trial):

| Trial | Namespace | new-run | resolve-run | local fresh-state lookup |
| ---: | --- | ---: | ---: | ---: |
| 1 | research-ship | 64.34 | 14.82 | 7.76 |
| 2 | ship | 55.64 | 13.55 | 0.47 |
| 3 | research-ship | 110.49 | 13.74 | 0.40 |
| 4 | ship | 56.30 | 13.94 | 0.54 |
| 5 | research-ship | 56.59 | 13.45 | 0.41 |
| 6 | ship | 58.90 | 14.48 | 0.43 |
| 7 | research-ship | 58.53 | 13.89 | 0.38 |
| 8 | ship | 56.72 | 13.66 | 0.40 |
| 9 | research-ship | 63.73 | 72.88 | 0.45 |
| 10 | ship | 61.13 | 14.49 | 0.42 |
| 11 | research-ship | 56.06 | 13.74 | 0.48 |
| 12 | ship | 58.39 | 18.64 | 0.61 |

Observed resolve median 13.92 ms (range 13.45–72.88), local lookup median 0.44 ms (range 0.38–7.76); sums 231.28/12.75 ms. At 188 static constructors, illustrative accumulated saving = 188 × (median difference 13.48 ms) ≈ 2.53 s, or 188 × 218.53/12 ms ≈ 3.42 s using observed mean difference. Less than 1% of 625.88 s suite elapsed, even before actual concurrency/critical-path effects. Call-sites are not executed counts; this is an upper-level estimate, not a measured suite or candidate speedup.

**DEFER** removing the real resolve-run subprocess in fixture creation. Existing native semantics and path safety are worth preserving for such small observed opportunity. Do not weaken coverage or broaden scope based on this microbenchmark.

## Focused experiment 2: bounded concurrency and compiled-artifact provenance

Prerequisite: exact compiled test binary **and its embedded source-root/runtime fixture identity** must exist. Selected six exact tests of baseline run_intelligence, discovered directly by `<compiled-run-intelligence> pr104r3 --list` (6 names):

- pr104r3_completed_research_rechecks_declared_inputs_without_approach
- pr104r3_consumed_file_is_a_freshness_input
- pr104r3_pending_row_still_checks_active_dispatch_reads
- pr104r3_progress_table_cannot_expand_dispatch_write_scope
- pr104r3_qualified_owned_bare_filename_stays_freshness_input
- pr104r3_sibling_audit_lifecycle_ownership_and_consumed_inputs

Old release-proof test executable SHA-256 `F968FC5A7C6CD26705BEDD46F8A43CC3C64F3C6A7A0DD218C8CE28449B8A465A` discovered these same names. First baseline trial used filter `pr104r3 --test-threads=2`, fresh isolated HOME/USERPROFILE/TEMP/TMP/config dirs, fake Git profile, unpublished test-state scope reset to intended fixture defaults. Observed wall 4.717 s, RC101, 1 passed / 5 failed / 174 filtered, 0 ignored/measured; stdout SHA-256 `E2AD9A84854DE794828A77D227C136A29DFE97A337CA2B03054DE14960EAA712`, stderr empty SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`. All five failures report `b3_home_resolution_failed` from fixture identity resolution. Read-only binary inspection confirmed compile-time CARGO_MANIFEST_DIR points at the ephemeral release-proof source worktree removed by preflight after the historical verified run. That exact path is absent, no active registered worktree exists there; historical raw 869/869 remains valid for the original run. No restoration of historical path, source change, or retry was performed. This is an **environment/fixture invalidation** (not proof of a product or thread-safety regression), and the timing must not enter candidate comparisons. No higher-thread arm was executed; no improvement claimed.

**Key negative control for artifact reuse:** same compiled bytes, source SHA, and selector inventory is insufficient when required embedded source root has expired. Preserve source-root/runner/path identity and lifetime in compatible artifact scope. Do not substitute an unrelated worktree, alter historical state or infer reusable PASS from a binary hash.

T005 and T007 both launched bounded Windows compiler work concurrently after plan acceptance. Do not add another compiler or time a matched benchmark amid those operations; those timings would be confounded. T004 therefore hands off the following exact experiment to T010 after admitted dependencies and contention-free verification coordination:

1. Verify stable, clean detached 97b3ad1/tree4a8fee5, actual source path and pinned Rust 1.100.0; compile just `cargo +1.100.0 test --offline --locked --test run_intelligence --no-run` once with fresh private target and 2 build jobs. Record command, cold compile time, actual compiled binary hash and manifest root existence. Do not run a full baseline suite. Confirm selectors independently with the compiled runner `pr104r3 --list` and the six identities above. Record any compile failure separately.
2. Run warm existing binary, order-balanced 2,4,6,6,4,2 `--test-threads` trials, same physical host/CPU availability, source, toolchain, test binary, selected identities, process environment except fresh independent HOME/TEMP roots of comparable path length, actual Git config and dry-run behavior. No concurrent compiler/benchmark activity; record observable confounders. Preserve individual raw stdout/stderr and RC, elapsed, actual discovered/executed name parity, expected filtered count 174, 0 ignored/measured, all six PASS for each accepted arm. Stop on first actual unexpected execution/parity failure and retain it distinctly.
3. Compare per-arm medians/ranges and raw durations; with n=2 per arm do not claim tail behavior or generalize to full suite. If 4/6 threads introduce contention/isolation failures or negligible benefit, **DEFER/REJECT**. If independently measured, meaningful repeatable improvement with identical behavior, T010 may document/test narrow bounded invocation settings only for applicable measured scope, subject to independent correctness/fixture review and unchanged mandatory final platform/ancestry coverage. No aggressive global concurrency default or scheduler.
4. Retain previous exact source-space negative and successful fresh native identity as a matched provenance control. Any selected implementation requires discriminating positive/negative controls and verification at candidate SHA, independent review, rollback limited to task-owned changes. User's benchmark targets are engineering aspirations, not achieved outcomes.

## Decision

T004 **CHARACTERIZE**. The largest demonstrated avoidable work remains full-proof duplication and evidence-processing retries (T005/T008/T009). Preserve existing immutable fixture mechanisms; defer low-payoff resolve-run elimination. Investigate bounded concurrency under uncontended conditions and stable artifact provenance, then implement only evidence-backed improvements in T010. No test assertions, required cases, negative controls, source paths, production runtime, default context, historical ledger or receipts changed. Runtime token/cost, actual fixture-specific wall-clock savings, full-suite acceleration and quality improvement remain UNKNOWN/not demonstrated. No new complete suite executed.

Verification: historical source and raw identities checked as stated; 12/12 focused native path parity observed; first concurrency arm invalid environment RC101 retained. Master Plan's targeted test verification is pending the stable-root focused T010 continuation, not promoted to PASS by this characterization report.
