# v2.9.8 T005 — GitHub fix-commit file pagination (F04)

## Scope and independent characterization

- Development baseline: `8814a1d2c522def86b27426968107eb774476189` (Master Plan validated; runtime unchanged from roadmap main `ae6927fe74deffe57dc6d99993fcf8aa9caa243c`). Historical production baseline remains released `6e0523afe25e037a76e74c4488ae7110a3fdc35f`.
- Source lead: [Decision 030 F04](../decisions/decision-030-post-v2-9-7-roadmap.md), derived from the external product audit §3.1. The auditor observed a source/contract mismatch, not an actual live GitHub failed resolution.
- Primary contract: [GitHub REST Get a commit](https://docs.github.com/en/rest/commits/commits#get-a-commit) (checked 2026-12-29). Default JSON's 300-file pagination threshold differs from the maximum explicit `per_page` of 100; up to 3,000 changed files are exposed. The response's commit information is static across pages.
- Baseline resolve path in `src/pr/github.rs` (original lines 4227–4275) requested page one without parameters, later pages with unsupported `per_page=300`, and interpreted a shorter response than 300 as completion. The existing integration fixture returned the same entire commit object for each page, hiding the contract mismatch.

## Evidence and fix

The deterministic local mock now models the default 300-file threshold, explicit maximum 100, cumulative provider cap of 3,000, and per-page response overrides. Actual native CLI `b3 pr resolve` was exercised through existing canonical receipt, account, thread, commit ancestry and current-head gates; all provider interactions were isolated to the mock. No real GitHub API request or mutation was made.

**RED:** on unchanged production source, the targeted regression placed the required path at row 301. The old request sequence made two calls and the strict endpoint mock rejected the second with simulated HTTP 422. CLI RC1 `PR_API_ERROR`, zero resolve mutations, test RC101 (0P/1F, 29 filtered). This reproduces the request-contract failure in the mock, not an observed live 422. Exact targeted raw log SHA-256: `248EAC39E519073B1D1F9389DB627B1F9D704048B46891BE1AD23ED457DC7350`.

**GREEN:** existing resolve preflight now uses a bounded private `verify_remote_commit_paths` helper:

- Every request, including page one, explicitly uses `per_page=100&page=N`.
- No more than the configured `max-pages` and 30 provider pages may be requested. Each observed page must match the requested commit SHA, contain a valid array with at most 100 records, and have nonempty unique current filenames. A previous name can prove an old path only with a nonempty rename witness and a `renamed` status; malformed/contradictory evidence fails closed.
- Success requires actual positive evidence for **every** requested path after validating the complete observed page, including unchanged receipt-bound second paths and later-page rename aliases. It can stop once those requested paths are proven, not infer provider-wide completeness. Short/empty/error/not-found/capped pages cannot establish a missing path. Incomplete diagnostic says proof could not be established rather than falsely asserting absence beyond the search bound.
- Existing canonical receipt, comparison ancestry, thread identity, authorization, local/remote pre-write freshness, reconciliation and post-write verification remain unchanged. No change to generic array pagination or broader provider interfaces.

Actual regression matrix: 27 cases, seven positive and 20 negative. Every case asserts exact request sequence and the mock thread's resolution state and mutation counter, with a separate PR identity.

| Outcomes | Cases |
| --- | --- |
| 7 positive, each RC0 `PR_RESOLVE_OK`, exactly 1 mutation | Single short page; full row-100 boundary; row-101 boundary; row-301/4 pages; early positive proof; later-page renamed old path; distributed receipt-bound required paths. |
| 20 negative, each nonzero RC, exactly 0 mutations | Missing second required path; provider 3,000 limit (30 requests although configured 100); short missing page; exact full page then empty; empty first; caller page limit; premature short page; 404/503 after full; empty body; missing files; malformed files; wrong/missing SHA with target; malformed item after target; contradictory rename status; invalid previous field; oversized page; duplicate current filename; overlapping second page containing target. |

The exact native GREEN selector ran in 32.73s, RC0, one selected test passed with zero failures/ignored (29 filtered); raw SHA-256 `D731DF5AA4BE6999808A46AF23D026FFE85CE5713ACD164C9B9C8493474D5064`.

## Scoped verification

Observed Windows x64, pinned Rust 1.100.0, Git 2.47.0.windows.1, Node 22.23.2, isolated build target and mock state; locked/offline commands.

| Check | Result |
| --- | --- |
| `cargo +1.100.0 test --offline --locked --test pr_feedback_lifecycle v298_fix_commit_file_pagination_is_consistent_and_fail_closed -- --exact --nocapture` | RED then GREEN as above |
| `cargo +1.100.0 test --offline --locked --test pr_feedback_lifecycle -- --test-threads=2` | RC0, 30/30 passed, zero failures/ignored/measured/filtered, 140.89s. Raw SHA-256 `E17B6CFA3BDCAC68687120098CA11505B4EA7827390551D16088AB66D1E6DFA4`. |
| `cargo +1.75.0 check --offline --locked --all-targets` | RC0; existing redundant import warning in unchanged tests/common/mod.rs. Raw SHA-256 `8FCF61B2928929F40363FB7AC4D5AF3868F4121BD919124ADDADFAF8BAFD67ED`. |
| `cargo +1.100.0 clippy --offline --locked --test pr_feedback_lifecycle -- -D warnings` | RC0, SHA-256 `8878B02AAA50717F03B553684ED2709B84654ABA18F49A1CBB4179C789E691CE` |
| `cargo +1.100.0 fmt --all -- --check`, `git diff --check` | RC0 |

Focused final source blob `ca5b93733fd624b1594c5b657cc19e1ec9c17d27`, test blob `9f7c1f104e340190cdb5bbf015373eb72ec0e8d3`. These are task-local checks; final integrated revision evidence must be produced separately. No live GitHub behavior or platform release acceptance is claimed. Independent reviewer acceptance remains separate.

Rollback: revert the focused T005 source/test/report change together on the version branch; do not alter unrelated campaign changes, provider review state, ledger history, or governance. The old pagination contract mismatch would return and should block further release readiness until resolved.

## R03 remediation (Master Plan v8)

Disposition: CONFIRMED_PRODUCT_DEFECT and CONFIRMED_TEST_GAP, isolated baseline `fac20f4a05a0030139e2e32ddc18d5cee84edd40`. Historical F04 evidence above remains valid only for its revision.

Primary source checked on 2026-12-29: [Get a commit](https://docs.github.com/en/rest/commits/commits#get-a-commit) and the provider's [OpenAPI schema](https://github.com/github/rest-api-description/blob/main/descriptions/api.github.com/api.github.com.json). The actual fetched schema references diff-entry for commit.files items; status is required and enumerates added, removed, modified, renamed, copied, changed and unchanged. previous_filename is optional in the general schema; the docs describe it for renamed files. B3 evaluates evidence sufficiency rather than imposing unrelated mandatory response fields such as patch or URL/stat metadata.

The historical source admitted paths without checking status sufficiency and did not consistently require a valid rename predecessor. The revised bounded parser validates every observed record before granting positive evidence; unchanged is recognized but not counted as changed, unsupported/missing/malformed statuses fail closed, rename requires a distinct nonempty predecessor, and a copy proves its destination only. Optional copy source identity, when supplied, must be a distinct nonempty string. Previous-name overlap with current names remains allowed; the provider schema does not establish global previous-name uniqueness and legitimate rename/copy relationships must not be rejected by inventing such a requirement. Existing SHA binding, unique current filenames, page validation, early sufficient completion, receipt/ancestry/authorization/freshness gates and error classifications remain intact.

The native disposable mock lifecycle regression reproduces the historical evidence insufficiency (RED) and verifies the corrected behavior (GREEN). No real provider was called or mutated. Historical mock records now have schema-valid status values, including the deletion fixture; 27 existing case identities remain and 14 status/identity controls were added within the same native selector. All 41 corrected outcomes assert exact page requests, expected status, resolution state and mock mutation count: 13 positive (one mutation each), 28 negative (zero mutations each). This establishes only controlled mock behavior, not a claim of live GitHub behavior or exhaustive provider correctness.

| Check | Actual outcome |
| --- | --- |
| Historical production with revised regression fixture, exact selector, separate disposable worktree | RC101, 0P/1F/29 filtered, 25.37s; regression assertion discriminated old behavior. SHA-256 `F3449197936401A28F3B7AA95D014BC8738DB58F0F43D07138A5DFDF32F52239`. |
| Corrected source, exact selector, `cargo +1.100.0 test --offline --locked --test pr_feedback_lifecycle v298_fix_commit_file_pagination_is_consistent_and_fail_closed -- --exact --nocapture` | RC0, 1P/0F/29 filtered, 60.43s, 41/41 control outcomes. SHA-256 `5B973AE278C57DE749DFD15A91E7DF4EF33EF0C0693EA2BD749CAD5D388565B0`. |
| Full scoped `cargo +1.100.0 test --offline --locked --test pr_feedback_lifecycle -- --test-threads=2` | RC0, 30P/0F/0 ignored/0 measured/0 filtered, 188.75s. SHA-256 `6FF18C590062CE694879B9B06747F3640185AC8BBAFA901A094B06539C7A6FEA`. |
| `cargo +1.100.0 clippy --offline --locked --test pr_feedback_lifecycle -- -D warnings` | RC0, 12.78s, SHA-256 `F0767B5D552367626C55983557E7C4B7928A8388A9414B3EAD77E7FA2F917643`. |
| `cargo +1.75.0 check --offline --locked --test pr_feedback_lifecycle` | RC0, 12.40s, one pre-existing redundant import in unchanged tests/common/mod.rs. SHA-256 `955740B731D6E79122D659AEFCECA72E211930DF222542D2F8253E6492B10C92`. |
| `cargo +1.100.0 fmt --all -- --check`; `git diff --check` | RC0. |

Windows x64, Git 2.47.0.windows.1, Rust 1.100.0, Node 22.23.2, separate worktrees, isolated targets and disposable mock state. Initial corrected-source build attempt RC101 before test execution because link.exe was not available in the original process PATH; raw SHA-256 `98A2F7FDE00BABD6E240065C6D36EDE38259725BE846DE12E416EF0B3C18E069`. MSVC BuildTools vcvars64 initialized the subsequent runner (no source or fixture edits between attempts). Source blob `7033af6ac3b4476d26c9272beaf0d080fe95108a`; test blob `8c843ba6616867598b9df88425b29f2c8b970762`. These are task-local evidence only; integrated T008 independent acceptance and exact T009 receipts remain separate.
