# v2.9.7 T008 — Windows resume-packet fixture portability

## Scope and status

**FIX integration test fixture only; runtime KEEP.** Investigated at verified integration base `24aabc1224e4503bbb9b9cbf1fe65fd65a927193` with the plan's read-only sources. Historical failed revision `df79c99051f4079d2ddfddd8e37d9053e13381f6` has byte-identical tracked `src/`, `tests/run_intelligence.rs`, Cargo.toml and Cargo.lock relative to this base (exact Git diff returned no path). The published v2.9.6 tag `ed2bd43cf9afd6362ae8137a12b6cb692a9c6b78` also has no difference in that path set. All actual Rust tests below used pinned Rust 1.100.0, offline, locked, isolated process-local TEMP/TMP and a unique external Cargo target. No repository runtime changes, budget increases, shortened-root-only acceptance, CI enablement, live host or performance claim. The historical reproduction and independent packet witness are evidence for the scoped repair below; proof of closure rests on the final exact test matrix and independent review.

## AC1 — actual historical reproduction

Historical C13 `full_suite.log`, SHA-256 `B8E44F4A9A1A870F8E902EC55A032C009817E5A1EECB1422D8FCEC96A5137B40`, lines 911–920: exact test `s41_v27_resume_recovery_trimming_priority_decisions_unindexed_findings_and_parity` panicked at `tests/run_intelligence.rs:15312:5`, expected T002 failure excerpt in `--resume-packet --include-logs`. Raw packet root prefix length 56, actual fixture repository length 96 (Windows canonical path, forward slash representation). Packet budget mode adaptive, 3,574 actual bytes / 4,096 max, status trimmed_optional, omitted_optional=1, log_excerpts._omitted=(+1 omitted; see logs_dir). T002 and T003 unproven-work blockers retained; open findings count=2, full failure evidence/log reference retained; no runtime false PASS.

Current candidate runs, actual exact selector `cargo +1.100.0 test --offline --locked --test run_intelligence s41_v27_resume_recovery_trimming_priority_decisions_unindexed_findings_and_parity -- --exact`. The three roots were independent, canonical measured lengths (actual root directory, not inferred configured string), process-local TEMP and TMP only. For the successful exact run, the harness does not print its fixture path/packet; diagnostic witness below supplies actual measured packet for an independently reconstructed same-length root. For negative exact tests the raw panic JSON contains actual fixture path.

| Root | Canonical root length | Exact fixture repo length from panic | Exit / selected | Actual result / packet |
| --- | ---: | ---: | --- | --- |
| Short isolated drive root | 19 | not printed on success | 0 / 1 | 1 pass, 0 fail, 178 filtered, 24.03 s |
| Ordinary TEMP child | 54 | 92 | 101 / 1 | 0 pass, 1 fail, 178 filtered, 7.79 s; exact line 15312; 3,542/4,096, trimmed_optional, omitted_optional=1 |
| Long historical-length TEMP child | 56 | 94 | 101 / 1 | 0 pass, 1 fail, 178 filtered, 8.06 s; same assertion; 3,558/4,096, trimmed_optional, omitted_optional=1 |

Both exact reproductions retained required T002/T003 unproven-work blockers, findings count 2, failed T002 and missing T003 evidence attention, and logs_dir ref; no wrong-assertion failure. All exact runs had zero ignored. Supplemental exact `cargo +1.100.0 test --offline --locked --lib guard::runs::tests::packet_helpers_dedup_trim_and_measure_fixed_point -- --exact` on long root: RC0, 1 passed / 225 filtered / zero fail or ignored. This helper does not replace the integration reproduction.

Raw exact logs SHA-256: short `855C5F6C7D73236F444DD8B713B8D68C42B222C997495276F85172516C7B2374`, ordinary `3A97DC3DC2DBD05236EEFBA32791DA037A5D2162A132279C0699D8CF71B781A8`, long `EA0CADA8D299D4DDE1D9C85C36C6E9A713562D9FCD966E048A246BB5290070D9`, helper `445C66780EA4F4F5EEB4B22990CCC3A23F4F01705FD209BD8E0B1CFEA3C74696`; command script `D8C37C4AA1B7316B72191AF2A2BE9F0A4B95E792416166E7DB59117F6F35ABF4`.

## AC2 — actual packet and shell cause

Independent disposable public fixture replay with source-equivalent published b3 2.9.6 binary SHA-256 `C7BAB2D69BE8C406CF192F192D6A843AC43C4C148092347DA8D36545C08A8724` replicated S41 plan, progress, committed T001 receipt, findings, T002 failed receipt, unproven T003, and temporary tight-budget setup. Separate fixture paths actual measured repo lengths 57/92/94. Native commands return RC2 for resume-attention in all observed adaptive/native packet cases. The renderer in packets.rs explicitly trims optional log_excerpts first, then completed_ids, then evidence_attention, then open_findings. Required unproven blockers and artifact refs survive; explicit `_omitted` tells the caller to inspect logs_dir. The native mode diagnostic is opt-in and unbounded by design; not a production budget change or substitute for the existing default adaptive tests.

| Fixture command | Root len | Default packet bytes (before failure) | Tight packet bytes / max (before failure) | Adaptive failed-packet bytes / 4,096 | Explicit native failed-packet bytes |
| --- | ---: | ---: | --- | --- | ---: |
| Original `echo FAIL_MARKER_V27 && exit 1` | 19 | 2786 | 2700 / 2766; omitted 2 | 3961; marker in parser-error excerpt | 3962 |
| Original | 54 | 3031 | 2980 / 3011; omitted 2 | 3542; omitted 1 | 4277 |
| Original | 56 | 3045 | 2996 / 3025; omitted 2 | 3558; omitted 1 | 4295 |
| Portable simple `echo FAIL_MARKER_V27; exit 1` | 19 | 2786 | 2700 / 2766 | 3652; marker | 3653 |
| Portable simple | 54 | 3031 | 2980 / 3011 | 3932; marker | 3933 |
| Portable simple | 56 | 3045 | 2996 / 3025 | 3948; marker | 3949 |
| Portable with 620-character filler output | 19 | 2786 | 2700 / 2766 | 3262; omitted 1 | 4362 |
| Portable with filler | 54 | 3031 | 2980 / 3011 | 3542; omitted 1 | 4677 |
| Portable with filler | 56 | 3045 | 2996 / 3025 | 3558; omitted 1 | 4695 |

**Two fixture defects, not a demonstrated runtime defect.** Original Windows verifier child shell is PowerShell 5; the `&&` command fails at parse time, with `ParserError` / invalid statement separator. The literal marker occurs in echoed parser-error source, not as executed stdout. Thus the short run's old substring assertion does not prove the intended command actually ran. The longer root amplifies repeated artifact/log paths and the long parser error, making untrimmed packet exceed 4,096; the adaptive renderer correctly omits one optional log excerpt. Required blockers, findings count and artifact pointers remain. The historical and current failures both follow this cause, not a new recurrence after a verified fix.

The semicolon command is supported in PowerShell and POSIX shells. Independent actual Windows witness (simple and filler variants) verifies raw log contains the exact stdout line FAIL_MARKER_V27, exit 1, valid failed receipt, explicit native excerpt with marker. Simple raw log length 408 bytes on this host (PowerShell progress included); the filler control 1,029 bytes. The filler proves real executed failed-command optional trimming at unchanged adaptive budget, even short root; simple control proves adaptive inclusion at each measured root. No blind or quantitative quality gain claim, no Unix execution claim from the Windows result.

Recommended repair is scoped to S41 integration fixture: replace nonportable failing command, require actual raw marker line, retain the existing required-field/trimming assertions, allow adaptive omission only if explicit omission metadata and preserved failure/blocker/log pointer support it, and prove actual marker inclusion in a separately selected native diagnostic or an independently forced optional-trim control. The default mode/budget and production runtime stay unchanged. Re-run exact selector short/ordinary/long after repair and test both marker and omission paths; do not close T008 until confirmed fix review and evidence.

## Immutable baseline evidence

External evidence held outside repository in the isolated T008 evidence directory; manifest SHA-256 `8BD50295182EEE74AFB925D1576D76C742DE73F03DA3DF0D003953E6D7CFC86A`, 106 raw files. Baseline witness script `7F9B177F2594C0E8480BD80C8593C4126993C9A37CA013D69DC24F744811D11A`; command records `3596A044E1A32FCF2027350FA15A4A1A61379CABDF9C6A758ABE3E93BBAB5C45`; portable filler script `F00DC59D58C1580B30CB66FD83CB47CB660528732B8839CB3323A2DFE8F29116`, records `ADE1F17F98AFD9C8D59FF250455948E07A1617570D3F95555830F22E2793F794`; simple script `5CEDC8597EA3D44966BC6D1F8BC6D45D6D2C8722170A3E3A56B2769722AFD6B3`, records `5907144C16D90383AD7E312E74A8CF8489005675A36FA03DD12AE434680865D3`. The initial external witness helper had a case-insensitive command-shadowing setup issue and was interrupted before actual b3 execution; corrected helper used explicit git.exe in a new fixture tree. It is not counted as a product or test outcome.

**Pre-fix disposition:** confirmed test-fixture portability defect requiring scoped correction; no runtime correction demonstrated.

## Scoped fixture correction and final AC2 evidence

After the two reproducible causes above, the owner-authorized v3 plan amendment (#161) merged at `a9c6ad33ba75ffa2bb38b3b653b72b45a9ffa0cf`; T008 fingerprint `a1452c6a4184c081820ee2917e14f1bae73b0623c6b8970066129eb03bd31869`. Native eligibility and expanded WAVE_OK were confirmed before editing. The only changed code file is `tests/run_intelligence.rs`, only the S41 fixture body; the runtime, Cargo manifest and lock, default context and packet budget are unchanged.

- Steps 6 and 10 use portable semicolon command sequencing, require native VERIFY_FAIL with exit 1 and the **actual emitted marker on its own raw log line**, not a parser diagnostic containing command text. Step 6 checks default adaptive mode at the production default 4,096 B, real excerpt if retained or exact omission marker and explicit budget metadata, preserves both T002 failed/T003 unproven blockers and exact logs_dir pointer, and separately observes excerpt inclusion in explicit fixture-local native mode (config immediately removed). No raised production budget.
- Step 10 uses a deterministic 620-character output filler, verifies actual marker and native excerpt before calculating the existing tighter test-only adaptive limit from the untrimmed packet (capped at the unchanged production default). Asserts exact adaptive trimmed_optional status, measured bytes <= test cap, explicit omission marker, and prior findings preservation. It therefore proves real executed optional-log trimming rather than relying on the Windows parser error.
- First corrected source SHA-256 `C5104CB72C6FC3D56EFD53A8EFD1D0471E66F46033942657B9245D5E023E396F` passed steps 6/10 and short root entire S41 (1/1 RC0, 41.83 s); ordinary/long both reached step 11 and failed the old unconditional `log_excerpts.T002` expectation at then-line 15755:10 (1 selected, RC101, 37.36/23.44 s). This is an observed same-class sibling fixture defect, not a new product false PASS. Retained these intermediate negative logs.
- Final S41 steps 11 and 12 preserve the original default adaptive JSON/compact no-leak checks for synthetic PEM and URL userinfo sentinels, respectively, and require retained diagnostics or explicit optional omission with failure blocker and raw log pointer. They additionally verify actual positive redaction marker / tail diagnostic and absence of secret sentinels in explicit native JSON and compact modes. Optional trimming cannot mask a redaction defect and the production default is restored. All prior requirements, invariants, open-findings, parity, recovery, failure and no-false-completion assertions remain.

Final candidate source raw SHA-256 `6307EB9F6449F964083C71E79EDDA230BF1326E8C216501ABCAAE68033D22C02`. Exact pinned Rust runs used the same selector, independently fresh process-local canonical TEMP/TMP roots of the same explicit lengths and a scoped external target directory. Success harness does not emit raw packet JSON; actual packet sizes and trim behavior are independently observed in the witness matrix above. Every final S41 run executes all sections including deterministic optional trimming and both redaction modes.

| Final fresh root | Canonical root length | Selected | Result / RC | Elapsed |
| --- | ---: | ---: | --- | ---: |
| Short | 19 | 1 | PASS, RC0 | 37.47 s |
| Ordinary | 54 | 1 | PASS, RC0 | 36.84 s |
| Long historical-length | 56 | 1 | PASS, RC0 | 37.74 s |
| Supplemental exact packet helper, ordinary | 54 | 1 | PASS, RC0 | 0.00 s |

Each S41 run had 178 filtered, zero skipped/ignored/fail; helper 225 filtered, zero skipped/ignored/fail. Fixture-only repair, not a measured runtime change.

**Negative sensitivity:** disposable source archive of exact scoped base with final candidate test bytes and only the old `&&` marker command restored. Mutation raw test SHA-256 `8D7661E235677B5DFCF20D7B987D84CC918748F9CB24A007808684A733A67975`. On a separate short root, the exact S41 selected 1, failed RC101 at new line 15293:5 `expected executed marker line, not parser diagnostic` (actual Windows PowerShell ParserError with marker embedded only in command diagnostic); 178 filtered, zero ignored, 9.64 s. Candidate source remained byte-identical (no mutation in candidate).

**Final gate evidence:** native strict context RC0 13,567 B always-on, 0 warnings; native diff-scope M/LOW docs-or-tests-only scoped, mechanical and symbol RC0; Git diff check clean; pinned `cargo +1.100.0 fmt --all -- --check` RC0 without modifying file bytes. No new Cargo dependency or new command. The focused exact verification and negative control do not claim broader full suite or unsupported hosts PASS.

Supplemental manifest SHA-256 `B283943A513521D6ECA3D3B86BBB5A36C698C41F410E7C8615CB717E3C652F05`, 33 entries including immutable prior baseline manifest, intermediate/candidate runs, final exact tests, mutation source archive/command/log, context/mechanical/symbol/diff-scope and fmt evidence.

Key SHA-256 raw logs:
- Intermediate short `60958DBCE1FD036B3EE4B6CAAFEF346344C4916C161FDE67F56491C846F41381`, ordinary `DF70E0853D08D4A551D926754DDE8E95A67DC5CFA3EB94F0A61C85CA56412F98`, long `84AC7D4A049531D191F1FF1DF0D08DCFCA77C10B6885E2A3088C6D8DFC7EE011`.
- Final short `F7D8D938814ED7B43CDBC85A9FC6D31EC3D41E5CFB76F52D251AE6522D770106`, ordinary `1654798539D43CA4B89EA6F99C78D83F26C5FE570220EFC2BF5E53C4546A3190`, long `902DED9A7EFCC428C48BD1F09E247E109CA1F732389A005661209737AB9CA5FD`, helper `CBE2C7D8AD90DEF1B242B98ADD7929853692649ADD264370A129D16F54817F51`.
- Candidate command script `AC2208B62934459DAE19BA4BF290E0483CED85CB16C024D8BAA692CEF0CFD39D`, final exact script `B192740898EEF67821C9CBCC443BAA65CA62E1178DF989AD8934E2CEA7513A9C`, isolated mutation log `6F90F61ECC10A11C273AABEFA0070E89541B66538135B765DAA2BCF7026A1E13`, mutation script `EF02D7218049CA278750C3D02062ED5845129649B6CB105D37AFAD3782AC3EBA`, source archive `28E40A849E930A1AA3F45A4105526F55E5630BA12408DAC0E8A8EAD208FD6043`.
- Strict context `CEFDCE0C75330D8081C0D2F796BE5DDCEBD7F33EEDE6E809FD58EA0DACE34DC3`; scope `F633C44312A95951EFCDC5C0A42EE513BC20D18F4D105CF0BFD66153293265BF`; mechanical `0A30097CB21141123E7BCE131417357AEC79D2BE900077CFA2953F243977C003`; symbol `D683EC5698FE2B6972B7A0CC7FD826DE4872CD727564BEC45EBC59CE299791BF`; fmt output empty as expected RC0.

**Disposition:** FIX test fixture (portability and genuine failure proof); KEEP runtime. Exact three-root matrix and helper pass, intended negative mutation fails, and independent fixture/security code review PASS on exact source. Parent integration/readiness gates remain authoritative. GitHub Actions DEFERRED_BY_OWNER; actual live Unix and other-host execution UNKNOWN. No claim that a fixture correction improved runtime performance or quality metrics.
