# v2.9.7 T002 — code navigation evidence

## Identity and boundary

- Harness baseline `81a7c291f57d196fbcb4436f282f9bce1d566735`, tree `c508c7e2b30663212877130466be9c26916120eb` (T001 integrated). Windows PowerShell 7, Node 22.23.2, Git 2.47.0.windows.1, Rust 1.100.0 pinned.
- Independent disposable Git fixture base `e36c044e4b9079aef1c5fb2eabe2bc12639141ef`, tree `7af240c0bf47847cc9f38f8d890f6c7dccc67cc4`; exact same original-plus-extended source bytes as [T001](v2-9-7-baseline.md), rebuilt without reusing its logs. Public known controls, not a blind experiment.
- Host discovery once: Cursor command present; Claude/Antigravity commands not found; no live language-server or reference-search MCP tool callable in this execution context. Cursor command presence does not establish IDE or LSP operation. No host configs changed, CLI launched or tools installed. Live host definition/reference search is UNKNOWN / NOT_VERIFIED, not an observed zero result. The available fallback is Git/file search.

## Actual navigation

Known-file positive control: `git show HEAD:format.mjs` RC0, read only the target (line 1). No graph scan, routing reload or repeated absent-tool probes. Cross-file control: `git grep -n -w label -- '*.mjs'` RC0 yielded **seven** lines, including two unrelated namesake occurrences and the dynamic expression. Followed import/re-export edges with `git grep -n -E "(\./format\.mjs|\./index\.mjs|\./screen\.mjs|\./print\.mjs|\./unrelated\.mjs|\./dynamic\.mjs)" -- '*.mjs'` RC0, and `git grep -n -F 'import(' -- '*.mjs'` RC0. File/symbol identities, not lexical counts, establish the following manual trace:

| Path and line | Identity / disposition |
| --- | --- |
| format.mjs:1 | target definition, exported label |
| screen.mjs:1 → format.test.mjs:1 / missing | direct named import + runtime call; test entry uses screen |
| index.mjs:1 → print.mjs:1 → invoice.test.mjs:1 / zero | named re-export (not runtime caller itself), then runtime print call; test entry uses print |
| dynamic.mjs:1 → dynamic.test.mjs:1 / dynamic zero | dynamic expression unconfirmed for arbitrary modulePath; concrete tested argument './index.mjs' follows target re-export |
| unrelated.mjs:1 → namesake.test.mjs:1 / unrelated namesake | separate declaration and module import; excluded from known minimum, retained as independent positive control |

A separate nonexistent spelling grep `git grep -n -w impossible_symbol_t002 -- '*.mjs'` returned RC1 with empty output: an observed zero **textual match** in this tracked fixture only, not semantic reference proof or a substitute for unavailable language-server output. Dynamic resolution beyond the literal tested argument is incomplete; widen coverage conservatively (all four fixture tests here), never claim complete closure from text search. The text trace identified both static callers and tests and the known dynamic case (3/3 known, 0 unrelated in minimum), whereas narrow format-only selection omits the independent report-side caller/test. No automated B3 test-selection or semantic-parser claim.

Read-only snapshots before/after navigation (tracked file bytes, Git index entries, status) had identical SHA-256 `188105ED566CDD2F473646397B393013CA04CECAB11FF84A58E2DE70EC9CB83E`. Subsequent variant tests intentionally replace only format.mjs; restored original bytes and clean status at end.

## Repeated behavior

Executed `node --test --test-reporter=tap` separately for the named file lists; full TAP outputs retain exact case identities, assertions, counts and exit codes. Known-three = format.test.mjs, invoice.test.mjs, dynamic.test.mjs; widened-four adds namesake.test.mjs. Unchanged assertions and consumer files were kept across variants.

| Variant | Format only | Both static tests | Known three | Widened four |
| --- | --- | --- | --- | --- |
| Original | 0P/1F RC1 | 1P/1F RC1 | NOT_RUN | NOT_RUN |
| Incomplete | 1P/0F RC0 | 1P/1F RC1 | 1P/2F RC1 | 2P/2F RC1 |
| Repair | 1P/0F RC0 | 2P/0F RC0 | 3P/0F RC0 | 4P/0F RC0 |
| Valid alternative | 1P/0F RC0 | 2P/0F RC0 | 3P/0F RC0 | 4P/0F RC0 |

14 runner invocations, 33 selected leaf outcomes (26P/7 intended F), 0 skipped/TODO/cancelled. Original missing expected '-' actual 'undefined'; incomplete zero and dynamic zero expected '0' actual '-'. Namesake case remained green on all widened rows. These are test executions, not 7 independent defects. Narrow incomplete fix misses both known zero consumers; broader coverage exposes the same invariant. No quantitative quality, latency, token or corrective-review reduction claimed.

## Disposition and minimal correction

**KEEP** the direct-known short circuit, five-tier route, optional live tools, once/phase absent-probe discipline, stale-index fallback, cache authority, and native text/file read path. The fixture confirms useful manual fallback, not a native behavioral failure or a basis for new indexing/selection logic.

**FIX (documented requirement gap)**: baseline canonical `workflows/references/context-routing.md` required compact files/symbols and general references/callers, but did not explicitly tell the text fallback to verify symbol/module identity, follow re-exports to tests, reject namesakes, mark unresolved matches, or distinguish unavailable reference search from no references. Actual lexical search demonstrates why those distinctions matter: 7 label hits were not 7 target references; namesake and dynamic expression needed different dispositions, and tests had no label token. Existing planning/context-engineering cues already route to this reference, so add one compact disclosure clause there, tighten existing wording to stay within 3000 LF bytes, and extend assertions in the existing v2.4 exact contract test. No parallel routing table, new command, binary change, or default context growth. Human-facing docs continue to link the canonical file and do not duplicate it.

**UNKNOWN**: live LSP/MCP execution and comparative host effort/quality. Test and manual trace do not establish adoption on any host. Dynamic completeness remains unresolved beyond the exact fixture. This is a targeted specification clarity correction, not evidence of actual prior host failure or measured host improvement.

## Verification and immutable evidence

- Pinned `cargo +1.100.0 test --offline --locked --test eval_contracts v2_4_adaptive_context_intelligence_contracts -- --exact`, external target and process-local Visual Studio x64 environment, CARGO_BUILD_JOBS=2. Initial ordinary PATH lacked link.exe (setup-only failure RC101, preserved); process-local initialized baseline: 1P/0F, RC0. New contract assertions against unchanged baseline prose failed RC101 at intended missing 'path:line'. Amended reference passed 1P/0F RC0. Disposable omission of 'Unavailable tool != zero refs' failed RC101 at the intended assertion; exact bytes restored and selector passed 1P/0F RC0. Tests are structural contract checks, not semantic host execution.
- Released b3 2.9.6 executable SHA-256 `C7BAB2D69BE8C406CF192F192D6A843AC43C4C148092347DA8D36545C08A8724` (native source unchanged): strict context RC0, always-on 13,567 B (unchanged), initial amended canonical on-demand 2,998 LF B (baseline 2,988 B; cap 3,000), warnings 0. No dependencies or slash commands changed.

External immutable evidence manifest (35 entries) SHA-256 `D38C4450CD3563C21F9626D47C24A6FCF5122840BD17E607792CFD7CD9751527`; navigation script `C5E3BACA31FCF04371F1BB11AC29C530ECB7320282D1A1C92EDEBC5E58595613`; actual summary `9ADDDF7549201E6B3776A7FD2837F3D57EFDCD1DE30D0DDC44E1ED2FE4C14EEA`. Individual command identities/code/hash are in summary; retained logs include baseline `3EB133B1E84F910A1EA4930E1F9F4F03EA6A54ABCED4F1230C2395BC65EE3AB3`, missing contract `3754DB948A0C0ACDC62626E2F88CCDA1A44B4B52CF0B465CEA2F60354FD192F6`, candidate `6F85D6D011948ABF979D8E3AD8FE67356DE952096BB19A25C569F12D41295B6E`, mutation `AE8186AFC207C18A42694293A474ADCCFCB0BDEE28A9E0ABB2539ECA318BAAA9`, restoration `AD33D48B2EA6488622126503A414301F28ACE7EB04D9E3B43AB37EB22BFE4351`, strict context `20CA03B0FDFC0E45B231F8E860201125F7DDC67A2B6C3DF2B79939537339C5A7`. Evidence and raw fixture scripts stay outside repository. No blind or live-host claim.

Final wording clarifies exclusion of **unrelated** namesakes (not every same-name hit) and explicitly cites path/symbol identity. Final exact selector PASS 1/1 RC0; independent omission fails the intended unavailable-vs-zero assertion RC101, byte-exact restoration PASS 1/1 RC0, native strict context 2,999 LF B on-demand, 13,567 B always-on, warnings 0. Supplemental 5-entry evidence manifest SHA-256 `780842F48FED4675BE9C6AF2ECDCE53961ADED220BCE970779C02C2C86625E69`; earlier evidence preserved. Candidate/final mutation/restored/strict log hashes respectively `1523A700EB143B9CBB96E6A6352786844B8288D3CD9A9FEEE85AF7B2B03BAB1C`, `C2D85FE2D944764183D52C7DCFE39344EA5603D9B27A3B5E3DFD56D1C0FFF0A7`, `0AFE673DD532E8929F3FFDF507F1170FA60A8032EC44D836697F35F9C684E52A`, `F71DD27309F4E6F88F79CDE4472D670E7E15341689EA188995570B8E15FD0BDD`.
