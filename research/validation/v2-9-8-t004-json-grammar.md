# T004 — JSON boundary grammar correction (F03)

**Scope:** v2.9.8 Reliability & Correctness Hotfix, [Master Plan](v2-9-8-master-plan.md) T004 / REQ4. Author-side verification only; independent integration review and final exact-candidate verification remain separate gates.

## Root cause and correction

The external audit identified a discrepancy between JSON whitespace grammar and B3's parser. At the frozen roadmap baseline `ae6927fe74deffe57dc6d99993fcf8aa9caa243c` (the parser is identical at plan commit `8814a1d2c522def86b27426968107eb774476189`), [both public parser entry points](../../src/json.rs) call `parse_json_inner`. Its initial Unicode `str::trim()` removed disallowed boundary characters even though `Parser::skip_ws` already recognizes exactly the JSON whitespace set. [RFC 8259 section 2](https://www.rfc-editor.org/rfc/rfc8259#section-2) permits only U+0020, U+0009, U+000A and U+000D outside strings.

The only production change is the shared boundary trim predicate. It now removes those four characters only, preserving the preceding contiguous leading BOM stripping and the existing empty-text diagnostic. No token, string, number, nesting, object ordering, duplicate-key or error-handling redesign. Non-strict duplicate last-wins and strict duplicate rejection remain unchanged. A Unicode whitespace-only string outside JSON is malformed; a valid string containing Unicode remains valid and preserves its contents. Historical optional leading BOM compatibility (including repeated contiguous leading BOMs) is intentionally unchanged, not a claim of exact Node behavior on BOM.

Read-only caller inspection: PR response processing, PR evidence/state and adapter metadata readers, structured test proof, and hook payload parsing. Raw JSON handed to either parser now obeys the boundary grammar. Some outer protocol callers intentionally normalize their text envelopes (for example required-case CLI input, NDJSON lines and provider stdout) before calling the parser; those distinct contracts were not redesigned or changed in T004. No claim that an outer envelope is itself validated as a raw JSON text.

## Deterministic evidence

- Baseline direct Rust module probe: 2 parsers × 17 codepoints × 4 positions = 136 observations. 66 mismatches (11 disallowed Unicode White_Space representatives falsely accepted at prefix, suffix and mixed/both boundary positions by both APIs). Internal negative controls already rejected. Corrected source: 136/136 expected grammar outcomes, 0 mismatches; compatibility rows unchanged. Independent Node 22.23.2 `JSON.parse` on the same non-BOM matrix: 68/68 matched the grammar oracle.
- Added regression test covers all 21 non-JSON Unicode White_Space codepoints and two format characters at five placements (prefix, suffix, mixed/both, after leading BOM, and nested array whitespace): 230 negative assertions across the two parsers. Four legal characters at four placements across both parsers: 32 positive assertions. A second test covers contiguous BOM ordering, Unicode in nested strings and escaped controls, empty and malformed documents, number/structural/trailing checks and duplicate-policy compatibility.
- Native author RED: the new regression test failed on original U+000B prefix acceptance, while all four other tests passed (RC101, 4P/1F). Native corrected GREEN: 5/5. Final exact paired standalone modules additionally compiled with rustc 1.100.0: pre-test production of the RED copy was byte-identical after LF normalization to the plan baseline; GREEN equals the final source, and the complete test modules are identical (test module SHA-256 `9e26690f0ccc4d0f6b8dee5eba5d3d6bfa746cd5b6092896431582121fd73713`). RED 4P/1F/RC101, GREEN 5P/0F/RC0.
- Initial candidate Clippy rejected complex function-pointer types in the new tests only. Replaced repeated test-only array types with a test-only alias and constant; final Clippy and all affected tests pass. Initial caller-run setup stopped before any test on a PowerShell reserved variable; corrected fresh isolated run passed. No test output is reclassified as PASS without a successful rerun.

## Executed checks

Windows x64, Rust 1.100.0 and actual 1.75.0 scoped toolchains, locked/offline, independent build targets and disposable caller profile. No remote GitHub writes or actual live IDE execution.

| Command (final source unless RED stated) | Observed result | SHA-256 of raw log |
| --- | --- | --- |
| Local Rust baseline matrix | 70/136 grammar matches; 66 mismatches | `4F01C9B423EB0E22AED37D4009788FFE4C2D003C2FE9DA50E7FC79F4FE89ACC2` |
| Local Rust corrected matrix | 136/136 grammar matches | `8F5C3D38CB1F68604639BD99FE95003E0671656E306835EF8A21234F306F4A9A` |
| Node 22.23.2 non-BOM matrix | 68/68 matches | `BFAC5A737DDB5D18C7C86BC41F42F54A47517E1FE0FC9B8CD41A98E29479229C` |
| `cargo +1.100.0 test --locked --offline --lib json::tests` (tests-only RED) | 4P/1F, RC101 | `3A1279EE02EAC1C217BA3E5E59E7905C987979269FD774DC5BC1C3439ADD1440` |
| Exact paired module RED / GREEN | 4P/1F RC101 / 5P RC0 | `AB8F7E91F039D5933D50A8C3642281BEBC8269672AA40CA9D312CAAD109C8CC8` / `91B605C7E252737A859C314216A43CD6B93140B02C7917F5C8AFE2C6D32EEA05` |
| `cargo +1.100.0 test --locked --offline --lib json::tests` | 5/5, RC0 | `BA9D6E27379F7183EF96D1E9D150D4977E8B4055CDF0D41A330FA0887B7CABBF` |
| `cargo +1.100.0 test --locked --offline --lib guard::test_proof::tests` | 4/4, RC0 | `35710BFC4FD7AED6DB03EDDAB9C1D7DA31C86473CDC483E7C30B6201A28A8361` |
| `cargo +1.100.0 test --locked --offline --lib hook::event::tests` | 8/8, RC0 | `8F79E4E330E609C252F8204CAC1EAFD88DB398514C63F4AF82CB41FCAB074FD0` |
| `cargo +1.100.0 test --locked --offline --test hook_integration v251_f04_hook_run_rejects_duplicate_json_keys -- --exact` | 1/1, RC0 | `5D92492736DB39B7E231419272B3A037A5D7A0249FA1897B91EF6E52DF5FF616` |
| `cargo +1.100.0 test --locked --offline --test pr_feedback_lifecycle pr_verify_and_merge_policy_reject_empty_gh_json_with_pr_number_mismatch -- --exact` | 1/1, RC0 | `12990864FF38AF6AB4960DAFB50568A950E31E5D60E40FFD0039FEA1B9503CA2` |
| `cargo +1.100.0 fmt --all -- --check` | RC0 | `67C9880BFB24FC0F6CDBCAAD8D0B1801B444D21B25BEB5291B9C2C8D0E89B633` |
| `cargo +1.100.0 clippy --locked --offline --lib --tests -- -D warnings` | RC0 | `D2E0633C49D073DB1C91C446AE2A36D8D8DD0AD0273D2C77D8F7908C4319C752` |
| `cargo +1.75.0 test --locked --offline --lib json::tests` | 5/5, RC0 | `8D4821B06FE13D88E509F4A61ECC300909746E80D3376E652AED69094D5582D5` |

The original Clippy RED log SHA-256 is `74FFDFB384902C88E69F9BB81AC67D0593E1F29A580FAEC2046BA5E3173A09B8`; it is retained. Exact final author-tested candidate source LF SHA-256 `48C78FB546125B0B6F6CFEBCDFB4EA4B911FAE85F99640795306CB0201E7DB72`, Git blob `600468551991a491e074962cf81f60ef9f65238d`. All raw logs and source probes remain outside production tree.

## Disposition and rollback

F03 reproduced and corrected at the shared parser boundary. T004 author-side scoped verification PASS; independent review and integrated Windows/Linux/native governance still require actual execution and acceptance under T008/T009. macOS runtime not verified by T004. No dependency, public type, CLI, schema, ledger or host-specific change. Rollback is the scoped T004 commit (parser and inline tests together), not history or state modification.
