# v2.9.7 T007 - optional Vitest evidence adapter experiment

## Disposition

**KEEP** existing runner-neutral `b3-test-results-v1` and Node event support. **DEFER** integrating a production Vitest adapter: an optional project-owned disposable converter successfully proved real Vitest cases through the existing interface, and all tested negative controls were rejected. No reproducible native contract gap warrants a new dependency, command, role, default context or source change. This is a Windows public synthetic experiment, not a supported cross-version Vitest adapter, live host integration or quality/efficiency claim.

Campaign input: `24aabc1224e4503bbb9b9cbf1fe65fd65a927193` (T006 #159 integrated). Source-equivalent published B3 2.9.6 executable SHA-256 `C7BAB2D69BE8C406CF192F192D6A843AC43C4C148092347DA8D36545C08A8724`. Existing cached Vitest **5.1.2**, actual `vitest/5.1.2 win32-x64 node-v22.23.2`; runner entry SHA-256 `39DB22F579ACF5639BBB17A261408DEBBDE03F4692C0C439E77E7F13AEBA74D6`. No npm install, network fetch, global change, private project source or new Cargo dependency. The initial default-sandbox cache scan hit EPERM; authorized read of the existing npm cache succeeded. No other runner version is claimed.

## AC1 - actual JSON conversion and case identity

Disposable fixture commit `3d182bc41393d49c6e2401161bfb149b41e16280`, tree `ee0caad45d2fbd22010869df3770a11c3cfe3166`. Clean tracked state restored after freshness probe. Package is a private empty ESM fixture; these three source files use Vitest globals:

```js
// same.test.js
describe('Alpha', () => { test('same', () => expect(1).toBe(1)); test.skip('skipped', () => {}); test.todo('pending'); });
describe('Beta', () => { test('same', () => expect(process.env.T007_FAIL === 'yes' ? 2 : 1).toBe(1)); });
// other.test.js
describe('Alpha', () => { test('same', () => expect(2).toBe(2)); });
// duplicate.test.js
describe('Duplicate', () => { test('same', () => expect(1).toBe(1)); test('same', () => expect(2).toBe(2)); });
```

The runner is launched as a child process, `node <cached Vitest entry> run same.test.js other.test.js --globals --reporter=json --outputFile=<new external nonce directory>/vitest.json`, with process-local test flag `T007_FAIL=no` (only the failed control sets yes). The first independent actual run of same.test.js alone selected four records: 2 passing, 1 skipped, 1 TODO, exit 0. The extended run selected five records (3 passing, 1 skipped, 1 TODO). No conclusion is inferred from the runner exit alone.

Disposable `runner.mjs` (external custody, SHA-256 `95543CC311444C596997E76CD29448963D522E8B0A94CE17A2F0FDCC3EE1965C`) spawns the runner and validates its structured report: new unique raw path, actual process exit and success agreement, a report start time in the invocation interval, repo-relative requested files, nonempty title and ancestor suite segments, recognized status, unique case identity and aggregate count agreement. No filename guess, `fullName` splitting or case-name-only matching. Map `testResults[].name` to the actual relative file, `assertionResults[].ancestorTitles` to suite array, `title` to case and `status` passed/failed/skipped (or pending)/todo to pass/fail/skip/todo. Unsupported status, invalid structure or ambiguous duplicate is rejected. Preserve actual runner failure exit and suite_failed. Write the product-owned runner-neutral document to the invocation's `B3_VERIFY_RESULTS_PATH`. The experiment records raw/output SHA-256, invocation interval, runner version/entry identity and command/exit in a sidecar; provenance is not a proposed new native schema field.

Actual positive B3 document:
```json
{"schema":"b3-test-results-v1","runner":"vitest/5.1.2","complete":true,"suite_failed":false,"cases":[{"file":"other.test.js","suite":["Alpha"],"case":"same","status":"pass"},{"file":"same.test.js","suite":["Alpha"],"case":"same","status":"pass"},{"file":"same.test.js","suite":["Alpha"],"case":"skipped","status":"skip"},{"file":"same.test.js","suite":["Alpha"],"case":"pending","status":"todo"},{"file":"same.test.js","suite":["Beta"],"case":"same","status":"pass"}]}
```

Native command (absolute fixture, receipt and external results-file paths omitted for portability):
```text
b3 guard verify-run --repo-root <fixture> --task-id PASS --scope scoped --relevant-paths package.json,runner.mjs,same.test.js,other.test.js,duplicate.test.js --verify-cmd "node runner.mjs pass" --test-results-format b3-test-results-v1 --test-results-file <external-result> --required-case "file=same.test.js|suite=Alpha|case=same" --required-case "file=same.test.js|suite=Beta|case=same" --required-case "file=other.test.js|suite=Alpha|case=same" --receipt-path <isolated-state-receipt>
```

Actual `VERIFY_PASS` RC0, proven_cases=3. Receipt exact scoped fingerprint `5367c1ad4432ea6862ee0668d39e8b279457d2f9`, proven cases digest `d040d629372d858333a0b46cbb034bc97c530204c03759114231ff306df3e25d`, receipt SHA-256 `048528664FFE16D8EE22C705D872CD66289DECBFA8FF7370EE33978C4D135540`. Run identity `20261227-2024-t007`; raw report SHA-256 `4D3E6A76E2AE38F39877C3DB3CAB6F90641D0F0CF4C18F77B477228A73335A2A`, converted SHA-256 `25682AD088DE047F192D4F9EA7C7F31C97ADFFDBB184F9B1D090E095EBECC82B`. Same name across two suites and across two files remained three distinct required identities. Unrelated skip/TODO did not invalidate proven requested passes.

## AC2 - negative controls and alternate positive

Thirteen further native verify-run invocations, using the same tracked fixture and explicit invocation-local external output path, with the indicated selector or controlled malformed/replayed input. Most reuse generated real Vitest JSON; the duplicate-native and malformed-native rows intentionally mutate converted B3 payloads as negative tests (not fabricated Vitest output). Runner RC0 may still result in native RC1 UNPROVEN.

| Control | Actual runner/report behavior | Actual guard outcome |
| --- | --- | --- |
| Alternate valid Beta same | Fresh 3P/1 skip/1 TODO, RC0 | RC0 VERIFY_PASS, one proven case |
| Wrong file | Fresh actual pass records; test exists in other file | RC1 wrong_file |
| Wrong suite | Same-name pass elsewhere | RC1 wrong_suite |
| Required skip | Alpha skipped, runner RC0 | RC1 target_skipped |
| Required TODO | Alpha pending, runner RC0 | RC1 target_todo |
| Zero executed | `--testNamePattern '^no selected test$' --passWithNoTests`, all 5 reported skipped, 0 assertions executed, RC0 | RC1 target_skipped |
| Failed unrelated required run | T007_FAIL=yes, 2P/1F/1 skip/1 TODO, RC1; required Alpha passes but Beta fails | RC1 VERIFY_FAIL |
| Actual duplicate | duplicate.test.js two identical suite+case records both passed, runner success; converter rejects ambiguity | RC1 VERIFY_FAIL |
| Duplicate B3 control | Fresh passing JSON, explicitly duplicate one converted identity | RC1 ambiguous_duplicate_target |
| Malformed raw JSON | Actual report retained; deliberately malformed direct input rejected by converter | RC1 VERIFY_FAIL |
| Malformed B3 control | Real report parsed, deliberately emit truncated B3 JSON | RC1 malformed_event_line |
| Stale raw | Attempt replay of previous real report rejected before conversion because not produced at this invocation's newly reserved raw path; old startTime also outside new interval | RC1 VERIFY_FAIL |
| Stale output | Preseed explicit B3 result file with valid earlier output, child exits 0 without writing output; old file cleared by guard | RC1 missing_results_file |

Totals: 14 verify-run invocations (2 PASS, 12 rejected; 8 UNPROVEN, 4 FAIL). No rejected receipt lists proven cases. Alternate receipt SHA-256 `5A43A2504FD387AB8AD987FEEC9811658706FF6A0C23D809CC7CF140DEA1CE75`. The alternate exercised actual fresh runner output and proof independently; all positive converted identities are consistent, not an invocation freshness claim based on identical payload bytes.

Actual receipt revalidation: unchanged exact command/scope and three required cases RC0 VERIFY_VALID; one changed tracked source byte sequence RC2 VERIFY_STALE; restored original bytes RC0 VERIFY_VALID; a new request for previously unproven TODO RC1 missing required case proof. Original receipt hash before/after identical. The stale-output preseed file no longer existed after native rejection. The actual older raw report startTime 1798377792137 ms was earlier than the supplemental new invocation-time control 1798377933807 ms. This demonstrates invocation-local custody and native clearing/validation, not external attestation against a deliberately malicious runner that writes fabricated evidence during the current invocation. A project-side adapter remains responsible for faithful runner execution, faithful counts and trusted producer provenance. Flaky/retried parameterized cases, shards, multiple Vitest projects, arbitrary reporter versions, interrupted runner, package integrity beyond the entry hash, and live hosts are not validated here. No general claim all duplicates in unrelated nonrequired records are globally rejected by native; the converter rejects all ambiguous identities, and the native targeted duplicate negative specifically proves the required target.

## Verification and custody

Pinned primary actual command: `cargo +1.100.0 test --offline --locked --lib guard::test_proof::tests::node_test_events_rejects_all_negative_controls_and_allows_unrelated_skip -- --exact`. Two successful exact executions, each 1 selected PASS, 225 filtered, 0 failed/ignored; the repeat corrected only the first batch exit capture (first command output indicated success but redirection swallowed the numeric echo, preserved). Actual repeat RC0. Process-local installed VS x64 BuildTools environment, unique external target, two build jobs; no full suite. Strict context RC0: 13,567 B always-on, warnings 0. No native/Rust/skill or wrapper changes in B3 repository; only this research report.

External immutable custody root named `B3-v297-t007-evidence` contains complete public fixture, disposable converter, native-controls script, actual raw JSON per invocation, converted output, provenance sidecars, runner logs, native receipts/rejection logs, explicit control summary, freshness summary, and primary Rust logs. Manifest `evidence.sha256`: 115/115 independently recomputed entries, SHA-256 `1F722A29A62FBF380DD1AF2520E03BF98099CF85397EE7595E228F3FF958CFF9`. Controls summary SHA-256 `E78CAB2C57AAC8D2E87424E180B546904A39C93EC8FE77ACE459F0BFB6818276`; freshness summary `1CA105925F5F4111A9EA8BF7551ACADA3C0E7389DE21FAE60195F5F806622381`; exact Rust repeat log `5FD2D6E70E94C43F71AF10FDD864CA3D6AF7F75897F204C195E9D8E0D9930D29`.

**KEEP the current native integration contract.** No production Vitest integration task promoted. GitHub Actions remain DEFERRED_BY_OWNER; unsupported live hosts and platform evidence remain UNKNOWN/NOT_VERIFIED. This demonstrates case-proof compatibility for one optional isolated Vitest reporter version only, preserving existing Node validation, not a measured quality improvement.
