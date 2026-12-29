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
