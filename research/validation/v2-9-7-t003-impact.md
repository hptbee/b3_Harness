# v2.9.7 T003 - change impact and test selection

## Disposition and identity

**KEEP existing native guards and current routing/verification guidance.** No demonstrated defect in the scoped native contract or missing guidance requires another heuristic graph, language-specific scanner, runner, or duplicated rule. The tested guards provide scope/risk and symbol advisories rather than semantic dependency coverage; a native RC0 cannot certify a selected or passing test. No source/instruction change, no new dependency or command. Unknown dynamic closure is explicitly incomplete and widened; live host/LSP UNKNOWN / NOT_VERIFIED. Actions DEFERRED_BY_OWNER.

Exact integrated task revision `07234674aa93094211512d19c8d8c65273873ce9` (T002/T004 integrated), master plan v3, T003 eligible. Windows, Node v22.23.2, Git 2.47.0.windows.1, Rust 1.100.0 pinned. Actual b3 published v2.9.6 binary SHA-256 `C7BAB2D69BE8C406CF192F192D6A843AC43C4C148092347DA8D36545C08A8724`, runtime source/Cargo unchanged from released tag in this candidate. Public synthetic disposable fixtures only; no blind, live-host, quality or runtime gain claim.

## AC1: affected consumers and actual runner

Reconstructed the exact five unchanged plan files/four formatter variants, plus the exact T001 `dynamic.mjs`, `dynamic.test.mjs`, `unrelated.mjs`, and `namesake.test.mjs`, each UTF8 LF one line. This produces two separate same-fixture Git baselines: unparenthesized arrow `790dd3571ef7e51cdbb95dd79a9c7fb176224708` tree `7af240c0bf47847cc9f38f8d890f6c7dccc67cc4`; parenthesized arrow `7c3457ac38770a5da4f4c270e682bacc818c9619` tree `688e210bbb01c76babd440d36216b06facd51884`. The only per-variant source edit is format.mjs: export const label = n (or (n)) => original `n === null ? '-' : String(n)`, incomplete `n ? String(n) : '-'`, repair `n == null ? '-' : String(n)`, alternate `String(n ?? '-')`. Consumers/test identities fixed.

Actual tracked test registry via `git ls-files '*.test.mjs'` (four files) and bounded `git grep -n -E 'label|import\(|\./screen\.mjs|\./print\.mjs|\./dynamic\.mjs' -- '*.mjs'` trace for both independent baseline repositories. Manual file/symbol identity from actual paths, not lexical matches or guard output:

| Changed definition | Edges to unchanged execution and selected test |
| --- | --- |
| format.mjs:1 `label` | named import screen.mjs:1 -> format.test.mjs:1 / missing |
| format.mjs:1 `label` | named re-export index.mjs:1 -> named import print.mjs:1 -> invoice.test.mjs:1 / zero |
| format.mjs:1 `label` | dynamic expression dynamic.mjs:1 `import(modulePath)`; actual test argument './index.mjs' -> dynamic.test.mjs:1 / dynamic zero |
| unrelated.mjs:1 `label` | different module identity -> namesake.test.mjs:1 / unrelated namesake, excluded from known minimum, included only when widening |

Both unchanged screen and print paths must be reviewed; filename or changed-path-only selection misses invoice despite its independent name. Known-three covers all three concrete caller/test entrances (3/3); narrow only covers 1/3 and misses 2 concrete (in original two-test subset 1/2). Known-three includes zero unrelated tests; widened-four includes one unrelated case as conservative control. Arbitrary dynamic paths are not proved by the literal tested argument or text grep: widen to all project tests here, or report unresolved closure where project-wide runner unavailable. Native scope remains advisory; FULL when closure unproven in existing static-analysis guidance.

Actual commands for each variant/syntax were separate `node --test --test-reporter=tap <file list>`. Narrow = format.test.mjs; both = format.test.mjs invoice.test.mjs; known = those two + dynamic.test.mjs; wide = known + namesake.test.mjs. Each syntax produced identical results; all zero skipped/TODO/cancelled.

| Variant | Narrow P/F, RC | Both P/F, RC | Known P/F, RC | Wide P/F, RC |
| --- | --- | --- | --- | --- |
| Original | 0/1 RC1 | 1/1 RC1 | 2/1 RC1 | 3/1 RC1 |
| Incomplete | 1/0 RC0 | 1/1 RC1 | 1/2 RC1 | 2/2 RC1 |
| Repair | 1/0 RC0 | 2/0 RC0 | 3/0 RC0 | 4/0 RC0 |
| Alternate | 1/0 RC0 | 2/0 RC0 | 3/0 RC0 | 4/0 RC0 |

32 processes, 80 leaf outcomes (62P / 18 intended F; two syntax forms). Original intended missing expected '-' actual 'undefined'; incomplete intended zero/dynamic zero expected '0' actual '-'. Unchanged namesake passed in every wide run, not target evidence. Two additional actual `node --test --test-reporter=tap` default discovery controls in plain fixture selected all four: incomplete 2P/2F RC1 and repair 4P RC0, zero skips. These are actually executed runner results, not a claim of native automatic semantic selection.

### Actual native signals and scope boundaries

For each of the four variants on both syntax bases and both declaration-rename controls, actual commands `b3 guard diff-scope --base-sha <exact base>`, `b3 guard review-inventory --base-sha <same base>`, `b3 guard symbol-check --base-sha <same base>` were run from fixture root. Both original empty diffs gave RC2 EMPTY_DIFF from scope/inventory; symbol RC0 with no findings. Six same-name body edits all returned scope/inventory RC0 XS LOW scoped/localized_scope, review_files format.mjs, required normal_execution/boundary_inputs, final false, inventory unit one path format.mjs and test_files=none; symbol RC0 SYMBOL_OK, dangling_refs=none, orphan_internal=none. The unchanged consumer/test coverage above is separately established by tracing and runner, not inventory's changed-test list.

Removing/renaming the declared exported label to replacement while all consumer/import paths stay fixed: actual **parenthesized** arrow symbol RC2 SYMBOL_FINDINGS (removed/exported label, dangling_refs=label(6f), orphan none), **plain** unparenthesized arrow symbol RC0 SYMBOL_OK (removed/exported/dangling/orphan none). Both native scope/inventory still XS LOW scoped. Actual wide runner for each rename RC1, 1 namesake pass, three failures (dynamic zero and two test-file import/runner failures because target export missing, not the formatter leaf assertion regression). The parser syntax control establishes supported declaration recognition, not an actual reference graph. Unsupported plain declaration remains an advisory limitation, not native semantic PASS. Separate disposable untracked src/orphan.rs `fn orphan_candidate() {}` observed RC0 SYMBOL_ADVISORY, orphan_internal=src/orphan.rs:orphan_candidate; removing the synthetic file restored original fixture. Advisory is non-blocking and not proof of dead runtime code.

All original and modified fixture paths restored, clean tracked/untracked status after each fixture. No product/runtime files modified.

## AC2: shared contract, config, uncertainty and parity

Separate committed fixture `d8157d18f5487340bfdbb14c97e4a050392290a6` tree `41eb17039c15eb2400a23194f7580f4a60053088`, exact synthetic files: src/contracts/types.ts `export interface Count { value: number }`; unchanged src/consumer.ts `import type { Count } from './contracts/types'; export const consume = (c: Count): number => c.value;`; package.json `{}`.

| Isolated edit vs exact same clean base | Actual diff-scope and inventory recommendation, reason, review | Actual symbol |
| --- | --- | --- |
| type Count.value number -> string, consumer unchanged | RC0 both XS HIGH, public_api_contract, full/shared_contract_change, required normal/boundary/compatibility/cross-component/failure, final required high_or_critical_risk and contract_or_invariant_change, architecture specialist; inventory contract_files=src/contracts/types.ts | RC0 SYMBOL_OK; unchanged semantic consumer not inferred |
| restore contract; package.json {} -> {"type":"module"} alone | RC0 both XS LOW, full/manifest_or_config_change, final required contract_or_invariant_change, extra configuration_differences; inventory contract_files=package.json | RC0 SYMBOL_OK |

These TypeScript/manifest fixtures exercise scope classification only, not TypeScript compilation or product integration proof. Inventory additionally names L1 architecture specialist for config while both report recommended_specialists=none; different layered fields, not scope mismatch. Compared scope/reason/risk/final values across 10 nonempty controls (including both contract/config) and two exact empty controls: parity 12/12. Configuration/contract signals require full even at XS/LOW, irrespective of narrowly passing tests. No attempted downgrade by changing selected test command. Intent/risk/closure/side-effects remain explicit existing decision inputs, not inferred solely from filename: no claim of general intent detection.

Existing `workflows/references/context-routing.md` T002 explicitly traces path:line/symbol identity, re-exports/callers/tests, rejects unrelated namesakes, marks dynamic unresolved and distinguishes unavailable tool from zero refs. Existing `workflows/references/static-analysis.md` already picks verification from consumers, closure, freshness, risk/isolation and native matched scope; FULL on unproven closure/cross-boundary, contract/config/manifest/critical/instruction, without downgrade, and receipt closure across relevant sources/configs. Runner discovery uses project configs read-only; native tools remain supplementary. No gap in these existing requirements demonstrated by this fixture; adding a generalized selector would overstate native capabilities and duplicate the canonical navigation rule. KEEP. Live language server wasn't available/observed; unsupported arbitrary dynamic resolution and live host effectiveness remain UNKNOWN.

## Reproducibility and immutable evidence

Actual exact primary `cargo +1.100.0 test --offline --locked --lib guard::inventory::tests::f11_inventory_and_diff_scope_verify_scope_parity_matrix -- --exact`: selected 1, passed 1, 225 filtered, 0 failed/ignored, 6.76s, RC0; unique external cargo target, process-local installed x64 MSVC tools and 2 jobs. The existing selector checks ordinary localized parity, instruction/full and large/full parity, delta-sensitive manifest changes; additional actual fixture controls above separately establish shared contract and config scope and observed selections. Strict context actual 13,567 B always-on, zero warnings; no new instruction bytes.

External evidence directory named B3-v297-t003-impact-v3: `evidence.sha256` 115/115 recomputed entries SHA-256 `C7B443D3CE937BDD85045D93698200AE5A3AD8B2E12438A9CE6B529039A6B133`; `summary.json` 75 recorded native/runner/trace/restored commands (excluding two discovery runs and separate orphan control, individually logged) SHA `3BD2DB2C5E5DA653776765C7998CD82F6FBE3CD941A51FE1B0720A9629B93B9E`; exact primary log `7C03928FEC8AFD35EE8EBA626E09B66863DD48AA540262E51BFB27CE604EBB1F`; reproducible fixture script `B438FE67B7E02C05C77247F55FBE17F267125CC381BFF19D9856CF057D35DCC8`. Earlier two script setup failures (PowerShell alias and relative .NET file path) produced no accepted test/native control outcomes; newly generated fixture files were isolated and final run used explicit absolute paths. No private data included. Native gates and parent independent review remain authoritative before integration.

**KEEP native and guidance.** T003 is characterized against actual public controls, not proof of a measured reduction in bugs or test count on real projects.
