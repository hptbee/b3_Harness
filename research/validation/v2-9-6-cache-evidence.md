# v2.9.6 T010 — Cache observation contract and bounded reproduction

**Disposition:** historical v2.9.5-T005 (C09) assessment COMPLETE, production candidate **REJECT AS-IS / DEFER**. Historical v2.9.5-T004 (C10) remains **DEFER v2.9.7+**. No production changes or performance promises.

## Method and identity

Source frozen at integrated release branch commit `12ae0bb36ed4f97e1ce02b98a62f0104c5eed4ba`. Exported two disposable source archives from this commit. The old Decision028 stable-input experimental patch changes only `src/guard/cache.rs` (same nonempty normalized anchor/scope; check only standalone without precomputed maps; record exact-scope copy). Confirmed base cache SHA-256 `840FCBF09997D4FCEC31E57F245BDB4F7849D7ED5EFB740314941FEF45172B26`, patched SHA-256 `537282541BB01DC896F353D179F91F105B8D6D81FFC8345DE66153FC78BD35D7`, exact one-file difference between disposable A/B source archives. Neither patch nor fault instrumentation is in the candidate repository.

Windows x64, Git 2.47.0.windows.1, pinned rustc 1.100.0 / Cargo 1.100.0; `cargo +1.100.0 build --release --offline --locked --bin b3` with isolated targets and existing MSVC/Windows SDK. Both report b3 2.9.5. SHA-256 A `B1F4C6BA2C4B7AB06D723F93BF3701D7D0B64F39E9F5AF0174C868E517A599D5`, B `64DE28493D776A7B5044BE95D8B3F6D95B1E7432798FBCEDE19A45A02DD7BEA3`. Both fixture sets prepared independently with identical deterministic commits and contents: 7, 259, 2051 tracked files. Small fixture commit `dd01efe313e803b83f7fd119a970c9f2f339532c`; medium `a0528bd7a6278362aa7a8823a51a519eaa899049`; large `b535dee40ef7f8f3a1d2e278841162d6864d6ed0`. Isolated state, empty Git global config, system config disabled, no remote, no credential use, no live workload.

Reference: [Decision028](../decisions/decision-028-v2-9-5-research-closure-and-deferred-optimizations.md) (historical synthetic data retained, not reclassified). Reuse the actual historical patch and fixture methodology, bounded to six timing scenarios and 69 non-timed trace scenarios. This repeats evidence against the current integrated source, not a new full campaign. No paid calls.

## Stable controls and coverage

A/B **69/69** stable scenario pairs match historical expected rc/status and normalized stdout exactly; **22/22** recorded artifact pairs match fields excluding legitimate timestamp/worktree ID variation. Trace event accounting: 31 cases remove six Git starts and one tree read, six remove seven starts and one tree read; 32 unchanged. Includes canonical equal reordered paths, exact dir, overlap, parent-child, disjoint, anchor-only, scope-only+graph, empty+graph, rejected full, all-explicit, single and multi-candidate reuse; between-invocation dirty/staged/index divergence, untracked broad vs narrow, restored, out-of-scope, instructions, manifest, ignored configuration, invalid ignore, missing cache and caller-scope mismatch. Dirty/staged/untracked/ignored recording controls also checked. These are **stable or between-invocation** controls, not atomic observation proof. Larger fixtures use only same/dir/disjoint/anchor-only and reuse controls; all other controls use the small fixture.

| Trace case | Git starts A/B | Tree reads A/B |
| --- | ---: | ---: |
| small same check | 16/10 | 2/1 |
| small same record | 15/9 | 2/1 |
| medium equal dir check | 16/10 | 2/1 |
| large disjoint check | 16/16 | 2/2 |
| large anchor-only check | 10/10 | 1/1 |
| large two-candidate reuse | 10/10 | 1/1 |

Independent stored-field supplemental control: using the different scope hash actually produced by the drift control below, create a separate synthetic identical-scope cache record from the clean baseline, replace only anchor_hash or scope_hash, and check restored clean content. All four tests (two fields x A/B) return rc2 with only the expected anchor_changed or scope_changed. Thus independently comparing both stored hashes is preserved for fixed observations, but this cannot establish freshness when the observations differ.

## Bounded matched benchmark

Predeclared three eligible (same small check, same small overwrite, medium dir check) and three ineligible (large disjoint, large anchor-only, large reuse-two-late) cases. Each 12 measured pairs + 3 excluded warmup pairs, alternating balanced A/B order (6 first per variant), seed 296010. Timing without trace using Stopwatch, same built binaries and matched fixtures. Timing window 2026-12-27T07:49:08.3826786Z to 07:50:09.9608217Z, no known heavy concurrent activity or interruptions (other campaign builds/tests paused; no own builds/trace in this interval). No rejection: **144 measured executions + 36 warmup executions = 180**, every pair matched expected semantic output. R-7 P95; descriptive difference of marginal medians `100*(A-B)/A`; paired-difference median and 95% bootstrap intervals with 10,000 paired resamples (seeded .NET Random, R-7 interval bounds; not the historical canonical Mulberry32 bootstrap generator). Small n limits tail and external estimates.

| Scenario | A median ms | B median ms | Improvement % | A/B P95 ms | Paired median ms | Paired 95% CI ms |
| --- | ---: | ---: | ---: | --- | ---: | --- |
| small same check | 407.88 | 264.37 | 35.18 | 424.72 / 280.42 | 142.53 | [133.42,147.71] |
| small same overwrite | 385.43 | 238.82 | 38.04 | 397.09 / 259.61 | 146.00 | [140.90,151.86] |
| medium dir check | 443.36 | 276.43 | 37.65 | 451.75 / 292.76 | 160.96 | [155.06,175.02] |
| large disjoint check | 436.99 | 435.90 | 0.25 | 454.21 / 449.89 | -0.14 | [-5.45,13.30] |
| large anchor-only check | 278.48 | 278.80 | -0.11 | 294.03 / 286.55 | 0.92 | [-7.08,5.67] |
| large reuse-two-late | 321.93 | 319.44 | 0.77 | 335.10 / 329.71 | 1.23 | [-3.09,7.46] |

Eligible stable inputs replicate large gains; ineligible intervals span zero. Timing is synthetic Windows command-path evidence only; workload distribution, native Linux/macOS, actual live runtime, token and lifecycle impacts UNKNOWN.

## Deterministic fault/drift controls — failed equivalence

Two **separately built**, non-timed experimental seam binaries use identical instrumentation in `get_tree_fingerprint` (`src/guard/verify.rs:1909–1916`) and the same A/B cache variants. Both pinned release profile. SHA-256 fault A `356B64F603AD46C066967CFC812B3864E11FDB1B9B77510E9E853EB4FF148B83`, B `ABC1994A23503BFF9FCD6D1C4277C54C7FCFC8A193BF2A2F8B797C4AB156BEED`. Scope guard matches canonical explicitly designated synthetic fixture root. The instrumentation returns a simulated second-call B3Error (not a failure of actual Git subprocess), or modifies only synthetic src/a.txt after the first successful get_tree_fingerprint returns from its inner implementation, before anchor comparison/second acquisition. Fixture restored after each case. No instrumentation in timed binaries. Null mode controls pass. 12 actual executions, four per mode: A/B check and record.

| Control | A baseline | B patched | Result |
| --- | --- | --- | --- |
| no fault check | rc0 CONTEXT_FRESH | rc0 CONTEXT_FRESH | parity |
| no fault record | rc0 CONTEXT_RECORDED | rc0 CONTEXT_RECORDED | parity |
| second-error check | rc1 T010_INJECTED_SECOND_ACQUISITION_ERROR | rc0 CONTEXT_FRESH | **failed** |
| second-error record | rc1 injected error; new cache absent | rc0 CONTEXT_RECORDED; new cache exists | **failed** |
| after-first-drift check | rc2 CONTEXT_STALE, reasons=scope_changed | rc0 CONTEXT_FRESH | **failed** |
| after-first-drift record | rc0 recorded different anchor/scope hashes | rc0 recorded identical old hashes | **failed** |

After-first-drift verified fixture content changed in both arms. The anchor hash in both records (also the clean value) is `f89f43dc6092ae2c5c46332000e1597251d09ac2`; A scope hash is `5f1d6fab87bad9365ee94f09e166615a1debcb58`; B scope hash is the clean value. Both use same declared path src/a.txt and HEAD. This is a **deterministic experimental counterexample** to the proposed optimization's observational equivalence, not a claim that a natural race occurred in production. Neither intentional fault injection nor mutated artifact is production code. No real HEAD/index concurrent mutation witness attempted; the worktree drift and second acquisition failure already disprove equivalence independently.

## Decision028 six-gate assessment

| Obligation | Witness and exact boundary | Result |
| --- | --- | --- |
| Snapshot ownership | `cache.rs:1334,1402–1413,1428`; `verify.rs:1227–1272,1994–2033`: initial HEAD and each independent acquisition, live symbolic HEAD read; no immutable tree owner. Drift record has separate observed values. | NOT MET: copied anchor silently changes observation window; no reviewed authoritative owner. |
| Observation equivalence | Stable 69 scenario pairs pass. Runtime seam worktree changed between acquisitions; A stale, B fresh; A record different hashes B old duplicate. | FAIL even with equal nonempty scope. |
| Error and diagnostic ordering | `cache.rs:849–885,1402–1413`: each acquisition errors immediately; second-error controls A rc1 / B rc0, A new record absent / B exists. | FAIL: hard error/publish suppression. |
| Coverage equivalence | Exact equal sorted paths (single/multi/dir), overlap/disjoint/empty or parent-child not reused, trace process counts, dirty/staged/index/restoration. Hash manifest binds PATHS and effective/index records `verify.rs:1720–1801`. | Stable tested subset PASS; not sufficient under drift. |
| Independent evidence responsibilities | Two independent stored-hash mismatch controls per variant; prior anchor/scope dirty-disjoint and exact record fields, instructions/manifest/summary checks preserved. Candidate still compares separate values but shares observed input and misses scope drift. | Stable independent comparison PASS, freshness FAIL. No ledger/receipt contract changed. |
| Existing shared fingerprint map | `cache.rs:1158–1180` explicit reuse map scope; unchanged reuse path (10 Git starts, 1 tree read for stable two-candidate); ineligible matched results unchanged, exact output/reason order. | Stable existing map path PASS; explicit map ownership cannot authorize standalone acquisition removal. |

Four existing exact C09 controls were rerun on the unmodified frozen baseline source archive after the timing window with pinned Rust 1.100.0, isolated target/state, CARGO_BUILD_JOBS=3. All four selected exactly one intended case and passed (0 failed, 0 ignored; rc0). Commands: cargo +1.100.0 test --locked --offline --lib guard::cache::tests::<case> -- --exact for the three unit selectors, and cargo +1.100.0 test --locked --offline --test guard_security_and_behavior context_cache_reuse_from_boundaries_and_fallback -- --exact for integration.

| Exact baseline selector | Passed / failed / ignored | Filtered | Test wall time |
| --- | --- | ---: | ---: |
| context_cache_inspection_with_maps_matches_standalone | 1/0/0 | 225 | 2.20 s |
| post101_a10_cache_rejects_dirty_reversal_of_watched_commit | 1/0/0 | 225 | 3.76 s |
| post101_a10_cache_preserves_unwatched_changes_across_check_maps_and_reuse | 1/0/0 | 225 | 3.23 s |
| context_cache_reuse_from_boundaries_and_fallback | 1/0/0 | 68 | 10.62 s |

Candidate exact Rust selectors: NOT_RUN (prototype rejected by deterministic fault non-equivalence before production promotion; the 69 matched stable controls and 22 matched artifact records remain actual executed candidate evidence). No full test suite or release-wide claim. Existing baseline tests cannot override the experimental falsification. Any future implementation requires explicit reviewed observation contract, independent revision/config/index/worktree freshness semantics, error equivalence and targeted regression witnesses, including those selectors and concurrent/fault controls. Do not substitute net drift guards or global caches for atomic evidence. Unix core.filemode resolution at verify.rs:1330–1339 adds another potentially mutable input. No further production design funded by this evidence.

## C10 remains deferred

`src/git.rs:1002–1025` converts authoritative true/false, missing, malformed and failed Git config into a Boolean/platform fallback. `cache.rs:1481–1501` caller validation and :659–664 candidate-specific check re-resolve policy after scope/summary and artifact eligibility. Lazy memoization would make a later different authoritative result or transient-failure recovery unobservable, changing path overlap and first-hit/error semantics. Canonical Decision028 found stable late/stale gains 8.03–21.32%, but first-hit P95 +5.01%, missing-only median -2.40% and actual workload frequency UNKNOWN. v2.9.7+ only after explicit authoritative/fallback distinction, stability and representative common-path evidence. No production or new T004 timing work.

## Raw evidence integrity and bounded interpretation

Scratch trace and recorded field outputs retained. SHA-256: trace-parity.csv `C6147624DC2D4406D261895DAF49A176E7296887FF0632C9FC92EEEFB50EA898`; record-parity.json `9B38632CBA07E9986BE57038461C8F3378D8AD2D0E8D2D347584C9F02144BE51`; fault-controls.csv `0CF66AF2A9336824C4A88637CCC87810DF0440AFDDBF15FED25C5750FA7C452E`; unequal-hash-results.csv `7D7442955B6F8FFA3BAF0B2A674082C13CFA2E77225DEFEE8D8B00DA3FAF8F51`; timing-paired.csv `95BD90745E2FA23A93C2368E13425F77A6731187EA2DCB063C8AEC416561DE8A`; timing-summary.csv `891E9991CF7B89E5C3A7EDD5EB4555913360F0281C1CFF58D3A191460D315D2E`. Public report retains raw measured pairs below; raw scratch logs are not committed.


| Scenario | Measured pairs (A/B ms, in iteration order) |
| --- | --- |
| large-anchoronly-check | 267.9126/276.0979, 278.8067/278.9906, 286.6179/283.9391, 278.1618/269.5029, 268.5968/274.9012, 281.7878/272.675, 282.0444/280.0204, 281.031/278.6014, 275.9194/283.7708, 272.0434/273.4215, 303.0886/285.4901, 271.1327/287.8469 |
| large-disjoint-check | 439.0621/440.697, 434.9264/449.8915, 445.9596/436.5855, 443.8241/426.6046, 440.5365/435.3452, 464.2859/436.4625, 427.6866/426.328, 445.6112/425.7445, 429.3621/431.5762, 430.3956/434.6481, 434.1277/449.8934, 431.7818/438.4305 |
| large-reuse-two-late | 314.161/321.3926, 320.906/322.2563, 312.4636/323.9474, 316.7204/314.3443, 322.96/309.7487, 324.6223/318.1176, 329.0855/333.4739, 326.7059/326.625, 342.3175/313.119, 329.1917/320.7703, 317.2231/314.4937, 316.1568/317.9531 |
| medium-dir-check | 408.8216/262.0512, 414.073/300.2253, 443.0527/281.5755, 451.1117/276.919, 452.5306/276.3452, 440.3034/284.1312, 436.9445/276.5107, 450.1888/272.1332, 428.8165/274.8738, 444.78/273.6996, 449.1869/273.3411, 443.6719/286.6561 |
| small-same-check | 411.3912/264.6619, 414.9954/270.2048, 427.2115/278.5268, 422.6843/268.8457, 409.0434/262.8725, 404.342/264.0762, 411.4637/256.1984, 387.7672/256.3856, 406.7197/282.7245, 394.2838/276.8235, 394.4087/258.9412, 401.2144/262.4326 |
| small-same-overwrite | 392.176/249.1792, 390.2831/237.434, 368.5978/240.1028, 384.8072/239.6475, 400.4588/241.8018, 385.9313/245.4942, 388.5255/237.6627, 382.7185/272.3596, 384.9349/236.9324, 384.8443/238.0005, 376.1719/234.8157, 394.3401/233.1272 |
