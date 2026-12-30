# v2.9.9 T031 - Local bounded parallel test profile

**Disposition:** CHARACTERIZE / retain existing scoped fixture optimizations. All four sampled thread settings were functionally successful for the selected cases, but competing local agent workloads confounded the timing matrix. No new global concurrency default, cross-binary scheduler, production or test implementation change, and no claimed aggregate speedup. A bounded four-thread single Windows final proof may be chosen by the coordinator after integration and environment preflight, with one verification owner and no duplicate full suite. Its time is a new-candidate observation, not a matched same-source speedup.

## Baseline and hotspots

Exact reviewed Windows historical v11 source `7c3ce51b0c11dd3254419c7e9407e6a407f0e70a`, tree `6d5acd535633e834d5475cbde53b70f861776022`, main `97b3ad1afb6527fdb4062861bf77936067d4a997`. Actual native full 889/889 across 16 suites, 2 test threads and 2 Cargo build jobs, 1567.385 s wall, suite subtotal 1562.55 s, no failed/ignored/measured/filtered. Raw SHA-256 `9723ab030f8d7cfbb05efd41dfd33d584f3f37b0cb93ec4fec4faa3a6dfee9b8`.

| Suite | Actual tests | Time (s) |
| --- | ---: | ---: |
| review_convergence_acceptance | 76 | 483.62 |
| run_intelligence | 182 | 452.99 |
| guard_security_and_behavior | 75 | 121.53 |
| merge_policy_security | 31 | 106.61 |
| pr_feedback_lifecycle | 30 | 90.44 |
| library | 243 | 85.61 |
| Remaining ten suites combined | 252 | 221.75 |

Top two comprise 936.61 s, 59.8% of full observed wall. Remaining difference between suite subtotal and full wall is 4.835 s; this is not isolated startup or compilation attribution. Existing warm v11 metadata, fmt, Clippy and binary-build gates are not comparable to clean compilation. Native Linux 903/903 full on the same source is a historical cloud observation (363.573 s), not a local native/WSL result or cross-host performance comparison.

See earlier [T004 source characterization](v2-9-9-t004-test-profile.md), [T010 matched scoped optimization](v2-9-9-t010-fixture-optimization.md) and [T025 evidence](v2-9-9-t025-benchmark.md). Actual fixture code already uses per-process immutable Git seed and private copies, unique PID/sequence paths, and state identity caching with safety checks. Existing bounded waits have specific timeout/process-ownership assertions. Source-only call-site counts and suite times cannot independently identify Git startup, clone, temp creation, disk, CPU or lock-wait cost. No reason to shorten those witnesses or introduce shared mutable state; no new isolated per-case profiler or CPU/RAM telemetry claimed.

## Actual local matched workload and limitations

Windows 20 logical processors; actual Rust 1.100.0, two Cargo build jobs, incremental disabled, offline and locked. Fresh private target. `cargo test --offline --locked --test run_intelligence --test review_convergence_acceptance --no-run --message-format json` returned RC0 in 38.211 s (one compilation). Fixture b3 SHA-256 `60c727175f52249bfb86596507a29d0023ea04676adb90bab63fffcf714e2f99`; run-intelligence executable SHA-256 `a6559aaa7368db87c14d13e9bb796d0a182e6d33955e05cba0abaec6664e9d04`; convergence executable SHA-256 `3cc49e9dcc9767ca3c0330da486a31fc5739acae5e92c9a6084fa262605e54c1`. Source root remains attached and exact. Direct discovery selected 6 and 4 identities in 0.015 and 0.042 s respectively. No full discovery or full baseline executed.

Each direct fixture-specific executable invocation used the same artifact and selected identities, process-local private HOME/TEMP/config roots under a checked neutral path, unique profile, Git file-only fixture transport, no inherited campaign state; pinned toolchain. One warmup at two threads, then the order 2,8,1,4,4,1,8,2 per group. The shell recorded actual RC, elapsed monotonic wall time, exact listed/executed case-name parity, footer, log hashes, and process-name counts for related workloads at each boundary. These samples are not continuous CPU telemetry; unrelated load and transient concurrent work are not excluded. Every trial passed without retries; workload varied in several arms because other local remediation workers ran their own targeted checks. No causal speedup or statistically generalizable tail claim follows.

Selected six `run_intelligence pr104r3` cases: the exact identities in T004. Selected four `review_convergence_acceptance pr101r` cases: the existing r5, r6, r7 and r8 specialist rationale/scope controls. This second group retains all existing positive/negative assertions. No revision, test, fixture, or assertion was changed.

| Group | Threads | Two observed wall times (s) | Median (s) | Exact executed case count |
| --- | ---: | --- | ---: | ---: |
| pr104r3 | 1 | 20.998,20.635 | 20.816 | 12/12 |
| pr104r3 | 2 | 14.069,13.848 | 13.959 | 12/12 |
| pr104r3 | 4 | 11.797,11.599 | 11.698 | 12/12 |
| pr104r3 | 8 | 11.283,10.268 | 10.776 | 12/12 |
| pr101r | 1 | 14.996,14.972 | 14.984 | 8/8 |
| pr101r | 2 | 10.431,8.262 | 9.346 | 8/8 |
| pr101r | 4 | 5.768,5.553 | 5.661 | 8/8 |
| pr101r | 8 | 6.823,5.543 | 6.183 | 8/8 |

Warmups: 13.390 s and 9.635 s, 10/10 cases, excluded from medians. Aggregate actual 18 trials, 90/90 case executions, zero failures/ignored/measured; other suite cases intentionally filtered, therefore unverified in this experiment. Compared with the two-thread median, four threads directionally reduce elapsed by 16.2% and 39.4%; eight by 22.8% and 33.8%. The six-case workload saturates at six concurrent cases and the four-case workload at four. Higher thread counts on tiny groups do not prove eight-thread full-suite safety. Two threads on the convergence group were 10.431 s with observed concurrent compiler activity on both boundaries and 8.262 s with no related process observed; both four-thread trials had no such processes observed at boundaries.

The separately planned adjacent 2/4/4/2 confirmation stopped after the first two-thread trial (8.292 s, four exact cases PASS) when other compiler work appeared. Do not count it as a matched control or repeat indiscriminately. Overall 94/94 selected executions, zero observed flakiness in this limited sample. No six-to-eight/global scheduler expansion, no changes to contributor commands pending comparable control.

## Outcomes

- Duplicate execution: prior T025 controlled equivalent-request witness 4/4 avoided duplicates remains scoped; aggregate denominator UNKNOWN.
- Median development feedback: directional selected group improvement only; desired 30-50% general improvement NOT_DEMONSTRATED.
- Total verification wall: no matching complete before/after same-source environment proof, NOT_DEMONSTRATED; Windows <15-min stretch target unproved.
- Parallel execution: use built-in bounded libtest threads, separate Cargo build jobs (2 in these observations), verify neutral writable temp/profile and artifact identity before expensive work, no competing builds or nested scheduler. Preserve one equivalent native verification owner, exact receipts, raw failures/cancellation, and mandatory full/platform/independent review gates.
- Fixture/async changes: REJECT speculative setup or wait rewrites; actual cost attribution and parity not established. No new dependency, runtime role, command, test exclusion, or default context. No source write or real ledger mutation.

Raw matrix SHA-256 `b7c257fe274faad90ffc9a273af39acc520d819d87bbd4a30db3ce493058c8cb` (case-insensitive hex). Evidence manifest: 46 entries; SHA-256 `9db74ee5329d21d5a7b0ef52f7ca3bbcb80b833bf83d4e8a29555ead7a6edbf5`. Private durable local evidence retains actual discovery inventories, trial output/identity including interrupted comparison, artifact hashes, build JSON/stderr and boundary process counts.

## Quiet-window adjacent confirmation (addendum)

After the first attempted confirmation was interrupted and the other implementation compiles completed, the coordinator admitted one bounded adjacent check. Same pinned retained convergence executable and original compiled source root, same exact four pr101r identities, source/test/manifests byte-identical to 7c3ce51, independently fresh neutral fixture root and private HOME/config per invocation; no compilation or full-suite repeat. At each before/after boundary the queried cargo, rustc, b3 and related test process counts were empty. This is boundary observation, not continuous system-wide CPU/memory telemetry or a guarantee that no transient unrelated workload existed.

| Trial | Threads | Wall (s) | Exact passing cases |
| --- | ---: | ---: | ---: |
| 1 | 2 | 8.5600451 | 4/4 |
| 2 | 4 | 5.6165510 | 4/4 |
| 3 | 4 | 5.6881706 | 4/4 |
| 4 | 2 | 8.4720942 | 4/4 |

Each actual RC0, zero failed/ignored/measured; actual case-name parity with original discovery, no retry. Two-thread median 8.516 s, four-thread median 5.652 s: 33.6% lower elapsed on this exact four-case warm workload on this host. Both adjacent comparisons show lower observed elapsed. This is narrow matched evidence (n=2/arm), not a general median-development or full-suite speedup. Remaining test cases intentionally filtered/unverified here; no tail, CPU, memory, flakiness distribution or cross-host claim.

Total selected executions across all retained trials: 110/110; the original contaminated matrix and truncated comparison remain separately accounted. No full proof repeated. Optional contributor-only four-thread invocation for the exact pr101r group is now supported by matching selected evidence, subject to authorized documentation scope and ordinary artifact/profile isolation and parity controls; no global/default change or mandatory gate relaxation. The two scoped groups' timing must not be summed as an estimated full-suite result.

Quiet-window raw JSON SHA-256: f6e100592526d53ba195c2981ac32cc7c273227bc131209d86bb12662eb432e6. Supplemental integrity manifest (10 entries, includes original 46-entry manifest by hash) SHA-256: c741bc27cc21819c1af1376d6f73bec059caded970c9f8a958823a036cac47a0.
