# v2.9.11 T003 — Verification baseline

**Status (2027-01-02 post-handover):** Node/TypeScript baseline independently accepted; Windows React/Vitest supplement independently reviewed by `b3-reviewer` (`ACCEPT`, no blocking findings) under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`. Original dated characterization below is preserved.

Status: **BASELINE MEASURED / pending independent review and integration**. Released Windows executable SHA-256 5eb36963c1eaf41d133898208d7f6fd22ea2ce0107ea4b327a73b4b0e34acb8b, exact released source tree 78fb6cdb788bc8496dcac5c1a8e6db319ba4b830. Local Windows/Rust 1.100.0; six threads/jobs; offline isolated source test fixtures.

The exact selector `cargo test --offline --locked --test native_core_behaviors v299_verification_tiers_preserve_scope_and_equivalent_execution -- --exact` passed 1/1 RC0, 33 filtered, 5.398 s. Raw log SHA-256 9ce4ac747315a7468fe657f65ea4daac3bfa44a7a88c554fd2d4c49979f83daa. It checks actual native scoped-vs-full rejection, shared-contract full trigger, fresh full execution, matching completed receipt reuse and separate distinct command execution. Echo commands are synthetic execution witnesses, not product behavioral test coverage.

## Actual local scope measurements

Eleven disposable deterministic repos, each seed/candidate Git commit and five repeated `b3 guard diff-scope --repo-root <fixture> --base-sha <seed>` observations. 55/55 RC0. Scope output is advisory classification, not dependency proof or a verification receipt.

| Scenario | Native recommendation | Risk | Reason | mean ms |
|---|---|---|---|---:|
| CSS only | scoped | LOW | localized_scope |138.2|
| React component | scoped | LOW | localized_scope |139.6|
| hook with unchanged consumer | scoped | LOW | localized_scope |140.8|
| Node/TS utility | scoped | LOW | localized_scope |141.2|
| shared contract | full | HIGH | shared_contract_change |130.6|
| dependency manifest | full | LOW | manifest_or_config_change |141.4|
| TS config | full | LOW | manifest_or_config_change |130.2|
| migration | full | HIGH | shared_contract_change |134.4|
| auth | full | CRITICAL | critical_risk |133.6|
| service + API modules | scoped | HIGH | localized_scope |137.8|
| formatting change | scoped | LOW | localized_scope |129.6|

Raw matrix SHA-256 54280b5949e9f554092c8effb5ded6377a3ab346d19ca46e310c6507dc6c01f4; cohort times descriptive only because overlapping targeted fixture work occurred. The unchanged hook consumer and multi-module examples show why native scoped recommendation alone cannot certify closure: existing workflow must enforce FULL for unproven closure, regardless of advisory recommendation. Do not weaken existing mandatory FULL requirements.

## Actual Node/TypeScript producer-consumer coverage and matched timing (AC2)

Published Linux v2.9.10 binary SHA-256 `d8fa6a483eb41bbb07acb8985715be234fc18d45988fbb62066b1cc97b49025d` matches the release checksum manifest. Release source commit `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`. Cloud Debian/Linux x86-64 kernel 6.18.64, glibc 2.41; Node v24.24.0 (built-in TypeScript type stripping and node:test), npm 11.21.3, Git 2.56.1. No dependency download/installation. The standard cloud runtime/global locations and Windows historical npm cache locations did not provide an installed React/Vitest runner. **At the original Linux Node-only stage React/Vitest runtime NOT_VERIFIED** (see later Windows supplement below), and TypeScript compiler/typechecking not asserted. The earlier Windows fixture T007 is historical only. No production source modifications. The fixture is deliberately small and real executable behavior, not a product benchmark or an inference from echo.

Frozen fixture: seed `2fdbf5b8f1acd4bac4a64cc409b78d5de9f6fb12`; LOCAL candidate `abc9c5400e599b7a094bd2f1826c509bf8004d06` tree `9bd261712b9121bc4bc73e2bc9e964d060553ecb`; BATCH candidate `db92b01b7802e423f575244858237876fccd46c9` tree `36d01864dd5b2e6e66ca13c63d1f5e895db994eb`. Explicit dependency graph: price producer → invoice → shared receipt; shipping → shared receipt; independent calendar has no edges into or out of this graph. LOCAL changes price rounding and includes all affected test files plus shipping source (an unchanged shared-consumer dependency); BATCH additionally changes shipping implementation while retaining compatibility, combines both producer tests and unchanged invoice/shared consumer tests. Same frozen tree within each pair and unchanged public assertion values. No random workload, dynamic imports, runtime/config dispatch or external I/O. This evidences bounded manually enumerated static closure for this fixture alone, never a general dependency detector.

All official positive attempts ran with a single native verify-run invocation and one Node runner invocation (test concurrency 1, actual runner event serialization, worker processes per test file). All applicable case identities were requested explicitly through `--required-case file=<testfile>|case=<case>` and `--test-results-format node-test-events`; full used `--scope full --relevant-paths .` and scoped/batch used explicitly enumerated relevant source and test paths, package.json and reporter. Command is `node --test --test-concurrency=1 --test-reporter=./tests/events.mjs <explicit test files>`. FULL selects all five files; LOCAL price/invoice/receipt; BATCH price/invoice/shipping/receipt. Distinct exact native receipts and raw event logs per fresh timed execution; no reuse in timed cohort. The starting point, both commits, test files and full native argument arrays are retained. Native classification gave LOCAL XS/LOW localized_scope and BATCH XS/MEDIUM localized_scope; BATCH is the integration strategy, not a new native recommendation.

| Scenario / arm | Independent repetitions | Real command count | Actual runner cases | Wall time ms per repetition | Mean ms | Median ms |
|---|---:|---:|---:|---|---:|---:|
| LOCAL / FULL | 5 | 5 | 45/45 | 1841.785, 2324.585, 1654.321, 1320.198, 1659.458 | 1760.069 | 1659.458 |
| LOCAL / scoped | 5 | 5 | 25/25 | 1698.423, 1115.297, 1469.185, 1142.648, 1044.289 | 1293.968 | 1142.648 |
| BATCH / FULL | 5 | 5 | 45/45 | 2370.576, 1900.643, 1814.874, 1584.776, 1235.506 | 1781.275 | 1814.874 |
| BATCH / batch | 5 | 5 | 35/35 | 1265.337, 1162.018, 1823.763, 1408.298, 1802.452 | 1492.374 | 1408.298 |

20/20 native VERIFY_PASS RC0; 150/150 runner cases total; zero fail/skip/todo/cancelled in positive cohort. Native full scope and scoped/batch have distinct obligations: the scoped subset does not certify full. Cases reduced by 44.4% and 22.2% respectively, observed mean wall time by 26.5% and 16.2%; no reduction in command count in these matched arms. Sequential counterbalanced paired order, 20 distinct fresh invocations; low observed 1-minute system load (0.40 start, 0.80 end), no simultaneous benchmark in this worker, no global machine exclusivity claim. Five repetitions are descriptive, not production speedup or confidence of universal closure. Actual preflight LOCAL 5/5 separate from timing; initial invalid FULL argument `ALL` was rejected RC1 before executing and corrected to dot-root (preserved raw first attempt). No repeated earlier 55 classification measurements or Rust selector.

### Discriminating controls

Producer-only direct test cases cover integer product and zero quantity. Independent fixed-value consumer oracle expects `invoice(125,0.5)="0.63"` and shared receipt `"0.63:Ready"`. During negative control change only producer `Math.round` to `Math.floor`; both consumer modules and their tests remain unchanged. Direct-only native verification reports PASS with two proven cases from the receipt (successful raw log not retained by native), but LOCAL selected 3/5 (2 actual FAIL: invoice fractional and shared receipt), and FULL selected 7/9 with the same 2 failures. Both native RC1 VERIFY_FAIL. This concretely disproves direct-file-only selection for even a localized diff and demonstrates the selected bounded consumer closure catches this seeded defect; not proof of unseeded defect recall. Restore exact original bytes; clean final Git status.

- Matching LOCAL fresh receipt RC0 VERIFY_VALID; same native command/path/scope/cases reuse RC0 VERIFY_REUSED (45.341ms, no child execution); reused receipt independently RC0 VERIFY_VALID. Reused receipt's identity retains the originating raw log reference, no new executed case count.
- Producer mutation invalidated previous scoped receipt RC2 VERIFY_STALE. Scoped toward full requested coverage RC1 VERIFY_CASE_UNPROVEN. Batch receipt explicitly tested at FULL with identical underlying command but expected full, ALL coverage: RC1 VERIFY_MISMATCH scope mismatch (receipt=batch, expected=full).
- Fresh BATCH exact receipt RC0 VERIFY_VALID. Actual native required-case proof, not exit-only claims. NO scoped/batch proof accepted for a mandatory full gate. Existing full trigger matrix and L4/L5 exact candidate/merged release duties remain unchanged; unknown closure, dynamic/config/wire/manifest/critical changes still require FULL.

### Custody and disposition

Private archive SHA-256 `d4aee5228f8f0f2866ddd0308a12c0fd7665a7d1229cdcbbfc367775174e7017`; internal manifest SHA-256 `47bc7b8c1c34463daca34b7ee42ab222b15952be190732b8e1a628fdcff0012c` (171 entries); complete JSON results `da5dcce54c3c29e8776a375438364d75e3e6eab8fea3364a92d1e5283f6305a1`, metadata `9e3e2ebb33561f7667dbe30900733562b3d3b9c7076072add413b6a9bbc27afd`, runner script `d9e44411b3f8d106f998a8d6c8b6a4c8cfaef74297eb6d07008928457310c0d8`. Archive includes fixture Git history and source/testing code, preflight native proof, failed argument attempt, full raw native logs/receipts and recorded extra scope rejection. For T009, bounded manual selection already works on baseline; no avoidable *native* FULL case, dependency computation gap suitable for automatic downgrade, or production inefficiency fix established by this fixture. Preserve existing policy and behavior unless further independent real evidence demonstrates a narrower eligible gap. React/Vitest was not verified in this Linux Node-only cohort; the separate Windows supplement below is unreviewed; no new production dependencies or benchmark platform justified. Token/cost telemetry NOT_EXPOSED.

## Windows React/Vitest supplemental baseline — handover WIP

The stopped author executed a separate Windows isolated fixture using the existing cached Vitest 5.1.2 runner (SHA-256 `39db22f579acf5639bbb17a261408debbde03f4692c0c439e77e7f13aeba74d6`) and strictly offline, script-disabled disposable install of React and ReactDOM 19.2.5. React SSR behavior and unchanged consumer exercised; no browser or live IDE claim. The initial attempt failed before execution due temporary spool containment; preserve the original matrix. Corrected fixture commit `7a387e2de426003fec5ae375541a9037ab71121f`, tree `7ff042a3ca3098753634c96f6f169227d04a187d`. Corrected raw matrix SHA-256 `90ef74c962bd87a1952f3ff53747b87f194cf74036862e9cbd6f7840f16466a6`. Handover inventory independently matched all 12 receipt and raw-report hashes listed in the matrix, but the planned semantic independent review and native T003 acceptance did not complete.

| Arm | Attempts | Real cases passing | Mean wall ms | Median wall ms |
| --- | ---: | ---: | ---: | ---: |
| FULL | 5 | 35/35 | 1428.978 | 1432.4667 |
| LOCAL | 5 | 25/25 | 1351.482 | 1351.6593 |

Observed mean ~5.42% lower wall time in this one small fixture, descriptive not a product improvement. Deliberate price producer Math.round→Math.floor mutation: direct-only 2/2 PASS RC0; unchanged consumer selected 3/5 with 2 failures RC1. FULL mutant not run. Fixture was left with the deliberate mutant in src/price.ts; do not treat its dirty state as a production change or as the clean timed candidate. Archived evidence and reproduction path are in the handover document. No further execution was authorized after owner stop. Review this supplemental evidence before accepting T003 or freezing T006; no new approval or general closure inferred.
