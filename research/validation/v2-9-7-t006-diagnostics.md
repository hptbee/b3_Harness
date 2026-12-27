# v2.9.7 T006 — verification diagnostics and receipt freshness

## Disposition and boundaries

**KEEP** the existing native verification and on-demand verification skill for this task. The tested contracts rejected all five single-input drifts, accepted the original valid receipt after each restoration, and rejected failed receipts. No reproduced false PASS or incorrect rejection under the existing contract justified a runtime/guidance change or a new classifier. Diagnostic classification below is the evidence-based judgment of the investigator, **not** a claim that native status alone identifies the root cause.

Campaign base `81a7c291f57d196fbcb4436f282f9bce1d566735` (T001 #158 integrated), Windows x64, Node v22.23.2, Rust 1.100.0. Native executable is the published v2.9.6 release SHA-256 `C7BAB2D69BE8C406CF192F192D6A843AC43C4C148092347DA8D36545C08A8724`; source has not changed since the released tag. Isolated disposable Git repository and isolated native state, no project credentials or external endpoint. Evidence complements T001's independently frozen V1–V5 matrix; these are public synthetic controls, not live host data, a blind pilot, or a quantitative improvement measurement.

The existing `src/guard/verify.rs` consumer checks validate command identity, current execution environment, scope/coverage, ancestry, source/tree and reused read-path freshness; the native receipt check already emits structured `VERIFY_MISMATCH`, `VERIFY_SCOPE_MISMATCH`, `VERIFY_STALE`, `VERIFY_FAILED_RECEIPT` and `VERIFY_VALID` outcomes. The verification skill already requires proof at current scope, rejects stale/mismatched evidence, distinguishes missing/wrong-environment evidence from PASS, and refers to the static-analysis contract for PREEXISTING_BASELINE. Preserve those contracts. A native guard exit can reject reuse without identifying a product regression. No new rule, receipt field, dependency, runner abstraction or statistical claim is warranted.

## AC1 — matched failure diagnosis

Fixture files, one UTF-8 LF line each:

- `package.json`: `{}`.
- `value.mjs`: `export const value=1;`
- `test.mjs`: `import test from 'node:test'; import assert from 'node:assert/strict'; import {value} from './value.mjs'; test('value',()=>assert.equal(value,1));`
- `env.test.mjs`: `import test from 'node:test'; import assert from 'node:assert/strict'; test('environment control',()=>assert.equal(process.env.NODE_OPTIONS,'--no-warnings'));`

The NODE_OPTIONS value is synthetic and process-local (not a user value). The committed base `5eb83a8e8c04cabefaee3b54f191faad192e3517` passes; candidate `81a7779772d327c44f0fab64dc23971479c51e36` changes only value to 2. Existing-failure candidate `928db6f54f1658e7115e35451f683a31a43b9f2a` adds only unrelated README.md to that failing commit (Git diff verified). The valid alternate `90b00fa1dc5849528756b7a786cdaad977652fe4` changes value to `Number('1')`. Native scoped runs used `node --test --test-reporter=tap test.mjs` with `value.mjs,test.mjs` scope (and recorded manifest). Environment run used the same Node executable and `node --test --test-reporter=tap env.test.mjs`, relevant path env.test.mjs, all at the alternate commit. Raw negative native TAP logs were retained; successful native receipts do not retain a separate log in this run, so direct Node TAP replays at the same exact commits/commands/environments establish positive case counts separately.

| Case | Native result (RC) | Direct TAP selected/pass/fail (RC) | Interpretation |
| --- | --- | --- | --- |
| V1 valid base | VERIFY_PASS (0), scoped tree b9ed0bf57e70 | 1/1/0 (0) | Valid baseline |
| V1 changed candidate | VERIFY_FAIL (1), scoped tree 22e9f7e423fd | 1/0/1 (1) | New regression: named value assertion expected 1, actual 2 |
| V2 same failing base/candidate | both VERIFY_FAIL (1,1), same scoped tree 22e9f7e423fd | both 1/0/1 (1,1) | Existing failure under matched conditions: same case/assertion; not a permission to waive required evidence |
| V1/V2 valid alternate | VERIFY_PASS (0), scoped tree d1c230a240f9 | 1/1/0 (0) | Corrected value passes same case |
| V3 identical revision/command, environment control present | VERIFY_PASS (0), tree 1b37db01c333 | 1/1/0 (0) | Environment control passes |
| V3 remove only process-local NODE_OPTIONS | VERIFY_FAIL (1), same tree 1b37db01c333 | 1/0/1 (1) | Environment-dependent failure (controlled input changed); not a source regression |
| V3 restore environment | VERIFY_PASS (0), same tree | 1/1/0 (0) | Matched positive rerun |
| V4 replace target with nonexistent absent.test.mjs (same alternate commit) | VERIFY_FAIL (1); verify-check VERIFY_FAILED_RECEIPT (1) | No TAP test cases or terminal counts (1), 'Could not find absent.test.mjs' | Runner failure; intended case not executed; product claim UNKNOWN/INCOMPLETE |
| V4 restore correct runner command | VERIFY_PASS (0), tree d1c230a240f9 | 1/1/0 (0) | Intended case executed again |

All eight completed direct TAP runs have exactly one selected case and zero skip/TODO/cancelled (5P/3F); missing-path run has no identifiable selected case rather than a selected failing assertion. The V2 reuse of the V1 failed candidate is the same run, not another independent defect opportunity. Native failed candidate receipt cannot support acceptance (`VERIFY_FAILED_RECEIPT: exit=1 status=FAIL`, RC1). A missing/timeout/incomplete runner can be diagnosed without judging the unexecuted product assertion. T001's matched independent baseline remains a corroborating witness, not aggregated statistical evidence.

## AC2 — one-input reuse rejection and restoration

Use one native PASS receipt from the valid base, exact same command, scoped relevant paths and process environment. Base remains committed and all one-input source/manifest changes are reverted by writing the original fixture bytes. For reproducibility:

```text
b3 guard verify-run --task-id T006 --verify-cmd "node --test --test-reporter=tap test.mjs" --scope scoped --relevant-paths value.mjs,test.mjs --receipt-path <isolated-state>/01-base-pass.verify --log-path <isolated-state>/01-base-pass.log
b3 guard verify-check --receipt-path <same-receipt> --expected-cmd "node --test --test-reporter=tap test.mjs" --expected-scope scoped --relevant-paths value.mjs,test.mjs
```

Check current inputs, not a historical target override. Snapshot the original receipt before any probes.

| Single changed input | Expected and observed native result | Restoration | Required response if change is real |
| --- | --- | --- | --- |
| None | VERIFY_VALID RC0 | Not needed | Valid evidence reusable only for its current claim and scope |
| Expected command adds trailing `--` | VERIFY_MISMATCH: command mismatch, RC1 | Original expected command VERIFY_VALID RC0 | Run actual changed verification command and assess its actual case selection; no reuse |
| value.mjs only, 1 to 2 | VERIFY_STALE RC2 (tree b9ed0bf57e70 -> 22e9f7e423fd) | Restore exact original source bytes, VERIFY_VALID RC0 | Re-run affected value/consumer tests at changed tree; native changed-candidate run demonstrated actual failing case |
| package.json only, `{}` to `{"type":"module"}` (not in explicit relevant paths) | VERIFY_STALE RC2 (tree -> 8359e6e5de9b) | Restore exact original manifest, VERIFY_VALID RC0 | Reverify with changed manifest/config; retain required full scope when configured by diff-scope/policy |
| Remove only process-local recorded environment variable | VERIFY_MISMATCH: execution environment mismatch, RC1 | Restore same caller env, VERIFY_VALID RC0 | Re-run relevant command with intended environment; compare matched inputs; do not expose values |
| Expected scoped -> full, identical relevant paths | VERIFY_MISMATCH: scope mismatch (receipt=scoped, expected=full), RC1 | Restore expected scoped, VERIFY_VALID RC0 | Run required full verification with ALL coverage; scoped receipt cannot satisfy full |

All five negative checks rejected and their five immediate restoration checks, plus initial unchanged, returned VERIFY_VALID RC0. No probes created a false acceptance. Original receipt SHA-256 `0D7AEC22A7383E2599378CB6D45A13B2E78C1B6F1A17F2996069D33215493236` before and after matches exactly; failed receipt checks did not mutate it. Fixture Git working tree is clean at end. Fresh successful verification after restoration is distinct from reuse of an immutable receipt. No full verification is claimed; T013 retains full acceptance gates.

## Verification and retained evidence

Native 22 guard command records, 35 hash-verified external entries (native receipts, negative native logs and command outputs). Nine separately executed direct Node TAP replays, 9 hash-verified raw logs. Primary exact check:

```text
cargo +1.100.0 test --offline --locked --lib guard::verify::tests::ia11_reused_read_paths_freshness_enforced_across_consumers -- --exact
```

RC0, 1 passed, 0 failed/ignored/measured, 225 filtered, test duration 20.00s. The process used an isolated Cargo target dir and existing x64 BuildTools developer environment. Prior setup-only attempts (ordinary shell missing link.exe; incomplete Professional vcvars activation) retained as RC101 and RC1, respectively; no selected test from those attempts and no product regression inferred. No source or test mutation. Strict context RC0, 13,567 B, zero warnings.

Evidence SHA-256 (immutable external files, retained by campaign parent):

- `controls.ps1`: `8C813E7E0E1CDF8A0333B6F1659259847FC6219AD7C6ADC30807619E4778DD5D`.
- `controls-summary.json`: `D813FCFD14573BEB800FEA14EA69D0D27704F2AF18FED891EE5597217D593774`.
- `controls.sha256` (35/35 verified): `F448CB20E6992B51BA6FFDAEECCA24EC8D4ED3EA0DF7F868F7230A60897BA164`.
- `tap-rerun.ps1`: `C09E4F24B3DFBFAEB0EE2BF6FD90211AF73A1DF8C522A820334DB79BB3FC663A`.
- `tap-summary.json`: `639785DB30FC936BD1A816F408C9BB834BC69962FA7558B4ED2C29E4B5C6D7AE`.
- `tap.sha256` (9/9 verified): `815C5B0398398E5643961F0F9047AB399146529B6C06D42FEA79F66AD8D0A925`.
- `rust-exact-vsdev.log`: `05D1EA691FFB8CE8A26EAF5FC4E0C7B0AE5E334758917773C1743E122D0BAA30`.
- Setup-only `rust-exact.log`: `0C89374A8B85475A300F9149BE88A0C85070C8A80485932FF2F4F97EA8C55049`; `rust-exact-vc.log`: `063E09B8AD9D4E88CC972B83E1C34301F0E462C2B7FDF5A69642C4EE8C6D7EC9`.

**No FIX promoted.** The existing structured receipt reasons are adequate in this matrix, and the matched diagnostic comparison needs explicit evidence, not automated causal inference. Required-case test-report conversion remains a separate T007 investigation. Live host/platform evidence, causality beyond these fixtures, and efficiency gains remain UNKNOWN/NOT_VERIFIED; GitHub Actions remains DEFERRED_BY_OWNER.
