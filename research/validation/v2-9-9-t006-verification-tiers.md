# v2.9.9 T006 - Lifecycle verification tiers

## Disposition and implementation

Base 7a7d7a2447cc89541318c90df0c16426ca6333d9 (isolated T006 worktree). IMPLEMENT existing workflow policy; no new native scope enum, CLI command, role, Cargo dependency, or classifier change. Source inspection found current native recommend_verify_scope_with_delta already escalates CRITICAL, manifest/config, shared contract, behavioral instructions, broad code/test size and three or more production modules; localized and ordinary doc changes stay scoped. Existing verify-check enforces scope and relevant-path identity. Unknown dependency closure is caller evidence, not something that can be inferred from the lexical/native recommendation alone.

The on-demand static-analysis contract now defines L1 Development, L2 Task completion, L3 Wave integration, L4 Final candidate, and L5 Post-merge; REUSE/LOCAL/BATCH/FULL remain existing verification strategies. Proven localized L1/L2 work avoids unconditional full suites; unproved closure/full recommendation requires full acceptance before gate advancement, and scoped never certifies full. Preserve actual L4/L5 mandatory platform/release/ledger obligations; canonical preflight may supply one equivalent actual full execution plus receipt, not a label or a claim of compatible native command hashes between distinct wrappers. Parent compares underlying execution identity and required obligations; distinct environment/platform/cases still need their own checks. This is orchestration policy, not execution locking (T005/T009 own active concurrency) or release approval. Skill links to one canonical reference, frontmatter unchanged.

## Actual discriminating regression

On Windows, pinned Rust 1.100.0, locked/offline, two build jobs and two test threads, private temporary profile/fixture/target. The exact native integration selector tests all five canonical tier labels and acceptance invariants, skill reference, actual disposable Git localized diff -> scoped, scoped proof -> full rejection, shared contract change -> full recommendation; actual synthetic full verify-run -> completed equivalent native REUSE, distinct command -> fresh execution, and full verify-check accepted. Synthetic echo commands exercise native evidence mechanics only, not a real product suite. Existing v25 scope/instruction/CI and receipt/config controls retained. No full test suite or performance claim.

| Actual check | Outcome | Duration (ms, command wall; not benchmark) | Raw SHA256 |
| --- | --- | ---: | --- |
| Exact selector RED on unchanged guidance | RC101; 0P/1F, 33 filtered, missing L1 Development tier | 39131 | 4D74BD368BF2A71AAB9C1A11ABDA3D240877EC2776DC989B2A8A3DF28D387E74 |
| Exact same selector GREEN | RC0; 1P/0F, 33 filtered | 7125 | 518647FEE4916106491B25BD9C2683407C7A77C1B87A8A2760340C9F990F8F42 |
| v25_verify_scope_cli_doc_boundary_reviewer_instruction_and_reuse_freshness | RC0; 1P/0F, 33 filtered | 4317 | D9A5F61689B6423D205C35DE9178E691E04DEDC57CCBF6169BC7299C640D279B |
| v25_f01_f02_xs_low_full_escalation_and_scoped_manifest_ignored_cfg_freshness | RC0; 1P/0F, 33 filtered | 23879 | D1C1F31F1DAB514C1E63943D886EDC7CD7EC1BB9925EC52011B3559FC89B0351 |
| cargo fmt --all -- --check | RC0 | 2427 | E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855 |
| cargo clippy --offline --locked --test native_core_behaviors -- -D warnings | RC0 | 17171 | DC3EC9CDFDF729BD545537822E82E7105FC46BA25DFB752D9E53C40ACC789862 |
| b3 context measure --strict (published 2.9.8 authority) | RC0; 13567 B always-on, 0 warnings | 79 | 1BEFC7F8C49AECB57CA0335A0954DFD5C224A5E365AF9E6B3C5FACEF5EE2B12E |

Test command: cargo +1.100.0 test --offline --locked --test native_core_behaviors v299_verification_tiers_preserve_scope_and_equivalent_execution -- --exact --test-threads=2; sibling selectors use the same command with their exact name. Initial runner setup failed before any test because PowerShell HOME is a read-only variable; only the temporary variable name corrected, historical setup note retained. RED/GREEN timing unequal cold/warm, not performance evidence. Evidence manifest SHA256 512A1118369F430851485D3E80A55C3E83B5B049B5A8A669DA335DD3DE9D79F1; raw logs outside repo. Existing native receipt semantics only; no fabricated formal ship receipt.

Verified source Git blob identities (before reporting-only commit): workflow 97b0fd3293562ac55f7dbc8521e261199d657022; skill cdb7e211f789a483055f9b216470b7e9863c8c2a; test 4b6fa08f4a57da01ec0222c47ea9a448ebc1144f. Source self-review: original behavior/negative controls preserved; no src/guard/scope.rs delta. Strict static budget unchanged. Independent nonauthor review pending Parent integration; Linux/full release gates not run at this stage. Rollback scoped T006 commit only, preserve raw evidence and rerun affected integration gates.
