# v2.9.8 T003 — F02 verified bare repository identity

## Disposition

**Confirmed product defect; corrected on the scoped T003 source.** Baseline plan commit `8814a1d2c522def86b27426968107eb774476189` from roadmap base `ae6927fe74deffe57dc6d99993fcf8aa9caa243c`; historical published executable from release `6e0523afe25e037a76e74c4488ae7110a3fdc35f` SHA-256 `ABA06E1A3209D84F1DBAA0BD11C17C5F6F6C170550EEEA7BDB883BD545725102`. Windows Git 2.47.0.windows.1, Rust 1.100.0 and actual MSRV 1.75.0. All fixtures and state directories isolated from the campaign ledger and user installation.

## Root cause and historical evidence (AC1)

The shared zero-Git upward walk in `src/git.rs` selected an enclosing .git marker before the existing common-dir verifier in `src/guard/paths.rs` could see the requested bare repository. This can silently write new run state under the enclosing normal repository's identity; an invalid placeholder instead rejects the genuine bare root. It also misroutes implicit config scope and context instruction discovery.

Actual Git `rev-parse --path-format=absolute --git-common-dir --is-bare-repository` returned the actual bare root and true for all three real fixtures. The original published Windows binary produced:

| Topology | Native new-run | Config implicit project path | Context instruction selection |
| --- | --- | --- | --- |
| Standalone bare | RC0, correct bare state key | Bare config | Bare root only |
| Bare under normal checkout | RC0, incorrect parent state key | Parent config | Parent root plus nested bare instructions |
| Bare under invalid .git placeholder | RC1 STATE_UNSAFE | Parent config | RC1 invalid enclosing .git |

The audit's historical Linux failure report is not assumed to prove all 15 original identities; T001 reconciles them separately.

## Implementation (AC2)

- Extend the existing bounded pure-FS ancestry walker to prefer a positively verified bare root encountered before a farther enclosing worktree or malformed placeholder. A nearer .git marker is still returned as before so downstream verification rejects malformed, unsafe or unsupported topology.
- Bare precedence requires the standard Git administrative shape: safe non-link HEAD, objects and refs directories, recognizable symbolic/detached HEAD and compatible configuration. This is deliberately stricter than promoting a coincidental partial metadata directory, without rewriting the existing direct verifier or Git directory format. A bare root lacking config or core.bare is supported; an ordinary .git administrative directory with absent/false/invalid core.bare is not reclassified. Existing bounded config parsing is reused with optional core.bare handling; explicit false, invalid, core.worktree redirections and unsupported config includes do not grant bare precedence. The parser preserves direct worktree-only behavior for existing callers and observes enabled config.worktree semantics.
- No new dependencies, Git subprocesses, state schema changes, hardcoded path heuristics for product projects, or generalized topology scanner. File ownership limited to `src/git.rs`, `tests/state_home_worktrees.rs` and this report. `src/guard/paths.rs` inherits the correction through its existing canonical-discovery call; no production edit needed there.
- Unchanged consumers reviewed: config auto-discovery, context, verify spool checkout detection, verified direct paths used by packets, precommit and hooks. A separate related implicit run-context config precondition gap from T001 is tracked under T002/AC4, not silently changed in T003.

## Actual regression and preservation evidence (AC3)

The same two exact discriminating tests failed on the predecessor with new tests only: the unit root selector returned the enclosing parent for an absent-config bare root; the integration selector created the wrong parent state hash. Both corrected tests pass. Initial corrected integration run detected a mixed slash normalization issue in the *test comparison* after actual state/config had already selected the correct bare root; the original failure log was retained and comparison corrected without weakening identity requirements. Exact final selectors:

- `git::tests::v298_bare_discovery_preserves_normal_admin_and_invalid_markers`
- `v298_nested_bare_state_and_context_use_verified_identity`

The unit matrix includes actual layout invariants, explicit true/false/invalid and absent bare settings, enabled config.worktree override, custom core.worktree/include rejection, partial refs/objects or malformed HEAD negatives, normal administrative directory controls and nearest malformed .git marker rejection. The CLI integration test independently derives the expected state key from actual Git common-dir, requires exactly that state directory, resolves from a bare subdirectory, and exercises config/context with PATH cleared. Parent .b3 receives no writes; the placeholder itself still fails closed.

Additional observed real Git controls on the final T003 candidate binary (SHA-256 `94A963AAD04BBA0FE9FB8052D024D69031D37A38C459C80218EBCB38514C79CB`):

- Six real bare layouts: standalone, normal parent, placeholder parent, no config, no core.bare, and Git 2.47 reftable. Actual Git identity correct; B3 new-run, implicit config and context RC0, exact independent state keys. B3 runs with PATH cleared; Git witness execution occurred separately.
- Three actual normal layouts: ordinary checkout, nested ordinary checkout and linked worktree. State keys match actual Git common-dir; linked shares primary key, nested retains independent key; implicit config selects each actual worktree. No new runtime changes in config or state paths.
- Actual Git accepted symbolic HEAD with no space, tab or two spaces after ref:, detached 40/64 hex and conventional reftable layout. It did not select malformed bare-like folders missing objects/refs or garbage/non-refs symbolic HEAD; the new precedence check preserves this distinction. No claim of general Git config/metadata parser completeness; deliberately unsupported custom layouts and stronger direct verifier constraints remain.

| Exact check (pinned Rust 1.100.0 unless noted) | Observed |
| --- | --- |
| RED exact unit / integration | RC101 each, intended identity assertions |
| GREEN exact unit / integration | 1/1 each; RC0, no ignored |
| Library Git siblings | 18/18 PASS |
| Library context siblings | 15/15 PASS |
| Full state_home_worktrees integration suite | 19/19 PASS |
| Full config_and_routing integration suite (before separate T002 changes) | 26/26 PASS |
| cargo fmt --all -- --check | RC0 |
| cargo clippy --offline --locked --lib --test state_home_worktrees -- -D warnings | RC0 |
| Rust 1.75.0 cargo check --offline --locked --lib --test state_home_worktrees | RC0; same pre-existing redundant Write import warning in unchanged common test helper reproduced on historical release |

Native test logs had zero failures/ignored for GREEN and sibling suites; filtered counts in exact/library selections reflect the explicit selectors, not silent exclusions. The full integrated campaign and Linux/required platform gates remain T009. Independent implementation reviewer separate from author; no ledger acceptance or release authorization inferred.

## Evidence custody

Raw logs stored outside the repository. Final normalized Git blobs: `src/git.rs` `d0112f1bbb68f04a7d573d80863abe2fe6549f6a`, `tests/state_home_worktrees.rs` `7157716bc92bdfd53a21a5b7d27fb336fb27215f`. Evidence SHA-256:

| Artifact | SHA-256 | Disposition |
| --- | --- | --- |
| windows-historical-topology.log | 8DBD540B49D7F4F9C5AF1DCA9D4316F57BD16DC38A449BC0DED29F252790A7A1 | Historical executable, observed root and consumer mismatch |
| red-unit.log | B4564F492C240747982D51A521A4457174FEE30AE9207D04FE2F5A499B5BCB0A | RED |
| red-integration.log | CBC0F91EBEF405DCCD9189B32CD962958BAD465EBA0B6EA4669726D8EDB669D9 | RED |
| green-integration-initial-normalization.log | C271B831E12E03037F6CE253C8DEA6875C93AE72D619D39FF9C9F1492CED93F8 | Test path separator issue retained |
| green-unit-final.log | 11F66AADCDC37EDA5777E6FB7D25D65195E1B532B504F58208C0AC4A8541DD32 | GREEN |
| green-integration-final.log | 0664EE81458C0D191DABD423A793B59F24AEEA23D5CE9FF7D05862617EDA54FB | GREEN |
| siblings-git.log | D7D8B94520839C7039515D337155350EC57070FCCD20BE04D14647173B1AC3DB | 18/18 |
| siblings-context.log | 44B5F56A66506F1D7F9F1AE72012925F7F274B0F8BFC8C7EE231BC76D9C7872B | 15/15 |
| siblings-state.log | A4960ED50DDE6B3532ACFE3D978530254E6302E80E5F7C326F3B78EE9260F891 | 19/19 |
| siblings-config.log | 393E4C3E64D80209F580F630D16D5AA024339C7AA6D2B5DC1A49381C565B851 | 26/26 |
| candidate-real-topology.log | C7E5CDEFE98E40417B439244A2BCA4B2D94A8539ADD3EE191B018832FE9624D8 | Six real bare cases |
| candidate-normal-topology.log | 7D0C58FB72D07B75672D906B8F0B916AB16116E3A8F4AEA7FC1BAB1B4EBD5B5B | Three normal/linked cases |
| fmt.log | E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855 | RC0, empty output |
| clippy.log | 9265428209377EC1060FA205273377AD9E0CCFBD9B244DEAE0C020D43A0F9569 | RC0 |
| msrv.log | 04DF3AD88EFAEBAF919FB6D4D30F62BD968B5A54BF45CF8E58364BE719CB0100 | RC0 |
| msrv-historical.log | 828477273AE807FC5F61293D4C75AE4A8441769000ACA3D47A84594917FA6D02 | RC0, unchanged warning |

Rollback is the scoped commit reversal followed by affected checks; do not alter any historical or active state ledger. No future milestone implementation, release version mutation, host validation claim or performance claim.

## Independent-review follow-up: unsupported complete inner admin

The original verified-bare correction is retained as historical commit 2cc33c973c9d2ef40892dbb542a30bd4bf33ba6f. Independent review found a related pre-existing boundary mismatch: a complete inner Git admin with explicit core.bare=false is recognized as an inner non-bare admin by actual Git, and core.bare=invalid makes actual Git reject discovery, yet B3 previously fell through to the enclosing valid worktree and created parent state. The owner-approved F02 no-unintended-parent-write contract requires rejection rather than selection of either unsupported identity.

The bounded correction separates complete structural admin detection from bare config verification. A complete non-.git admin is a discovery boundary even if its config is unsupported; direct verified resolution rejects it and guard state resolution cannot fall back to a path-only identity for that boundary. Context already requires verified resolution; the separate T002 implicit invocation route uses the same verification contract. Ordinary .git admin discovery remains unchanged, as does the older direct resolver behavior for incomplete shapes; incomplete shapes do not become newly discovered boundaries. No Git subprocess or unrelated topology support is added. Existing limitations of the bounded HEAD/config parser remain.

New exact native selector: v298_unsupported_nested_admin_never_uses_parent_state. Real Git rejects invalid boolean; explicit false resolves the actual inner common directory and reports false. Both inner root and objects subdirectory now fail B3 guard new-run and context resolve with their domain diagnostics; no state entries or either repository's .b3 are created. The old source with this test alone failed at the intended invalid-config wrong-parent guard RC0 assertion. The full state regression suite includes the prior true bare, valid/placeholder/plain parent and linked-worktree controls; the Git unit matrix maintains ordinary .git admin and partial objects/refs/HEAD controls.

| Artifact | SHA-256 | Result |
| --- | --- | --- |
| followup-red.log | 870BBB2079919BC2C92D6A923647066B9D8418B6D7CD4FC4FEAE8EE7CA8F092F | RC101, intended wrong-parent assertion |
| followup-green.log | 1E3A0EA26F2C614F8025D547FF01AEF08361CB1E0CA5BBDDA1625F441D278B07 | RC0 1/1, 19 filtered |
| followup-git.log | FF5003E5F784B5B62327E534BE11BA84126B55BAB17B8250939A1A007C6A5F38 | RC0 18/18, 209 filtered |
| followup-context.log | A7AD2C119856CA92618E8847FF8BCECE612D0D92C7341BD933946AEEBC8389A2 | RC0 15/15, 212 filtered |
| followup-state.log | BBCCD586558168CF4A6FDCBD738FEBCD0F192B4FB6C5177608EBBEAF09E29FBA | RC0 20/20, none filtered |
| followup-fmt.log | E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855 | RC0 |
| followup-clippy.log | 896EA342AC0E73C7CA2709B6D7B8F1DBCBE3D6A2D1224ECE568EBAAC85EA2ED6 | RC0 |
| followup-msrv.log | 61D894E1C2BC43ACE5E00554E738EF0446181B82341FF49A1E8E285CC92CE0C3 | RC0, unchanged historical warning |

Final follow-up source blobs: src/git.rs 8a6d3f6e36db36af1f10e39e44eb9929fb02bb5c, src/guard/paths.rs 73f0ead7b07c16245442c1d24a55899a04ed02ae, tests/state_home_worktrees.rs 4412180128a338e2bdf33f2dd9bbb54e8830bd30. These are Windows author verification results, not a substitute for the integrated T009 evidence or independent follow-up cross-review.

## T003 AC4 — F13: temporary Git index racy-clean omission

Plan v5 (independently reviewed, plan commit 3b094d3a7c82e52f7f59fa335eac403574894af1) adds the actual T001 Linux-discovered snapshot defect to this task. Raw T001 Linux characterization archive SHA-256 e7d057ec0196ea646da3fd4acb4e0114c71f60371aa2c73dd98bd6abf887e95b remains historical independent evidence. That natural fixture did not require custom Git stat configuration: real index sees edited content; fresh temporary-index mtime causes omission; preserving mtime restores expected blob. No performance or cache redesign is undertaken.

A Git index stores per-entry stat data; Git also uses the index file's modification timestamp to decide if a seemingly unchanged entry needs a content check. Copying only index bytes into a fresh file may suppress that check, losing edits from snapshots and their derived review delta. The narrow production correction acquires the source modification time from the already-open index file, copies as before, uses Rust 1.75 FileTimes/set_times to preserve the timestamp, closes the destination, and verifies exact destination timestamp before passing it to Git. Metadata/set-time errors and timestamp rounding fail with the existing failure prefix; no silent fallback. Real index bytes and mtime are never written. Existing concurrency/atomicity semantics for mutable worktree observations are unchanged; this is not a general concurrent snapshot atomicity guarantee. Cross-filesystem timestamp precision mismatch intentionally fails closed.

Deterministic Windows fixture on Git 2.47.0.windows.1 uses local-only core.trustctime=false/core.checkStat=minimal and a fixed same-second file/index timestamp pair. The file is edited with equal size and restored file mtime. Actual Git reports racy.txt as dirty, current blob 3e757656cf36eca53338e520d134963a44f793f8; old blob 3367afdbbf91e638efe983616377c60477cc6612. A deliberately naive fresh copy's add -u and write-tree retain the old blob. Exact test with unmodified predecessor 3a34d7e fails at the intended snapshot blob assertion. Corrected test passes both sensitive-exclusion modes, exact tree-to-HEAD delta path and unchanged real index. Additional native test covers missing-index unborn, staged unborn secret exclusion, clean tree parity, staged/untracked/deleted entries, forced checkpoint isolation, secret rejection and real-index identity.

Actual Windows CLI witness on corrected debug binary SHA-256 A42F2E2E920CA9B2EC2BEB1666F6C683C9EB0297161800F34C1D8D80964BEC9F: guard snapshot RC0 with current blob, guard diff-scope RC0 with review_files=racy.txt and delta_files=racy.txt, real index SHA-256 8685FA8F8B2CE0913EFA5BE9A1466CFA599A598FB07028E02B5D47EF0F270576 and exact mtime unchanged. No stale result is claimed as integrated candidate evidence. Linux exact integrated execution remains with independent T001/T006/T009 platform validation.

| Artifact | SHA-256 | Result |
| --- | --- | --- |
| snapshot-red.log | 02E93C14D901A6049A86B64B5C913A136C4816B2E6BD8B0C50448536655AD42C | RC101, intended wrong blob |
| snapshot-green.log | 7CAD372037259F903F36C5A8A0FA6242DFF6D066C0253CF347DCB0D6A14EB063 | RC0 1/1 exact racy selector, 227 filtered |
| snapshot-controls.log | D81C981CA7B8456D59A26388EA2FBAC102747F695327F83786B7B07CBE741F7F | RC0 2/2 new selectors, 227 filtered |
| snapshot-git.log | 2C42B156BB60A752CFFDA585C13A556DFD0273F665DA2F2A53497C325553BAEB | RC0 20/20 git::tests, 209 filtered |
| snapshot-cli.log | 0240BBCF46BB50554CC2CCE15C66EA7239F9DC97674DD3465A9C3FE3CDBBE3CF | actual native snapshot/delta/index identity PASS |
| snapshot-safety.log | DB0CC9458DD19207007DA2799D7DF37968B18A751941D88E722211D793C61318 | RC0 1/1 snapshot_safety_and_ignored_b3_isolation |
| snapshot-delta.log | 002ABA5E5579368D6EEE8AC7F61411C45A4A563DCBBA2EFC77E3DF3B927F8838 | RC0 1/1 v245_review_target_and_snapshot_identity_a01_to_a08 |
| snapshot-blockers.log | 98A85B25CA7C703B526BBEC3E51492DD1858791CDD21A09065C412161C1C525D | RC0 1/1 pr103_r3_01_snapshot_blocker_isolation_matrix |
| snapshot-fmt.log | E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855 | RC0 |
| snapshot-clippy.log | CD7EAC56DE5FDFDD8A3D0E34D7D20550280AD933AEDE28D04F05F9E4EF7E72D4 | RC0, library warnings denied |
| snapshot-msrv.log | F73AEDE6F16CE039D3E3EDF2087C7A5BB2348CAD5F991EB3B7F51CE7D90CB7C3 | RC0 Rust 1.75.0 check --offline --locked --lib |
| snapshot-msrv-tests.log | 391D521ABFD8564835223B66DFEB068C7F7A11B79DCB7531CBADC0C4AC398FBB | RC0 Rust 1.75.0 2/2 new selectors |

Tests executed with Rust 1.100.0 unless explicitly marked MSRV; all selected green tests zero failed/ignored. Exact library selectors git::tests::v298_snapshot_preserves_racy_index_mtime and git::tests::v298_snapshot_copy_preserves_normal_and_unborn_index_behavior. Normalized final source blob src/git.rs 6889c882a25253954ee42b1c9995a158d27d0e73. Existing historical topology commits and evidence retained. Rollback scoped to this correction only; no real state or index mutation, no release/merge authority implied.

## T003 AC5 — R01 administrative boundary versus verification

Disposition: **CONFIRMED_PRODUCT_DEFECT** on the previous exact candidate fac20f4a05a0030139e2e32ddc18d5cee84edd40 (Git 2.47.0.windows.1, Windows). Independent native CLI against a disposable nested bare fixture confirmed Git selects the inner common directory while B3 previously selected the enclosing checkout's state and context identity. The original candidate binary SHA-256 was 9934A938A1AD5EC00AAE0993D3EAB2011244225A7A69420360323D602C3E6CBC. No actual project state was used. Baseline guard and context commands both returned RC0 but the resulting state key/context instructions belonged to the unrelated enclosing scope: this is an incorrect success, not merely an error diagnostic.

Root cause: ancestor-discovery boundary recognition required the fully supported non-link UTF-8 HEAD / objects / refs shape. The correction separates structural boundary discovery from strict verification. Complete, plausibly administrative marker shapes with an opaque or unsupported representation stop the walk; only the existing strict supported layout can establish verified bare identity. Deliberately preserve genuinely incomplete and explicitly non-Git coincidental shapes, normal .git administrative ownership and supported bare/linked layouts. No Git subprocess is added. Existing guard/context consumers fail closed for unverified boundaries; ordinary configuration discovery may identify an inner non-Git preference scope but implicit run-context routing requires verified topology and cannot use the enclosing repository. No source edits outside src/git.rs and no relaxation of strict verification.

The Windows native regression checks unsupported empty symbolic-ref and opaque HEAD cases at the inner root and a descendant, guard state refusal with no state directories, context refusal, ordinary configuration preference path isolation, and rejection by implicit run-context routing, all with empty PATH. Unix-only controls additionally cover link-backed HEAD and object directories and Git's actual inner common-directory recognition; these require integrated Linux execution and are not claimed Windows coverage. The original partial-shape and ordinary administrative ownership controls are retained; the previously incorrect empty-ref expectation now requires the inner boundary without verified identity. Existing F13 snapshot tests also ran unchanged.

| Artifact | SHA-256 | Actual result |
| --- | --- | --- |
| baseline-red.log | 34888D5F5919D5A6C55B13F494EC826E08F47DED52A585733F02F2124686B71D | Incorrect parent state/context on immutable predecessor, Git inner common-dir RC0 |
| state.log | 976572C8DFD6324EA23E26BB4A056FBF6AB181ED3843409B78A225DEE785118C | RC0 3/3 selected v298_ state-home tests, 18 filtered |
| git.log | 7C62456EF692B4100DD22F6E76FA83B6F28CD409370B3EBD9919099191F98147 | RC0 20/20 selected git::tests, 213 filtered; includes F13 |
| msrv.log | 0DB309A12AC54354F8E26878B53CB7323DEFA8027F997C85BB13F9CD6F627AC0 | RC0 actual Rust 1.75.0 locked/offline library check |

Author commands: cargo +1.100.0 test --offline --locked --test state_home_worktrees v298_ -- --test-threads=2; cargo +1.100.0 test --offline --locked --lib git::tests; cargo +1.75.0 check --offline --locked --lib. The first two build attempts lacked the MSVC linker; the installed BuildTools environment resolved that setup failure, with no source/test workaround. All selected tests reported zero failures and zero ignored. These author results need independent review and integrated Windows/Linux exact-candidate verification; macOS is not verified. Rollback is scoped to the R01 commit, and prior recorded evidence remains historical.
