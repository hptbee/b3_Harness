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
