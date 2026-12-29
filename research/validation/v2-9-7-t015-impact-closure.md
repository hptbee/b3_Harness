# v2.9.7 T015 - lexical arrow recognition and consumer closure

**IMPLEMENTED (bounded native lexical correction and on-demand impact guidance).** Baseline commit 65a187de37ab345bd6878e9b221cc76bfb65182f (Master Plan v10, T021 integrated). No semantic parser, native dependency graph, new dependency, command, role, default context, or automatic wider test selection. Windows, Git 2.47.0.windows.1, Node 22.23.2, pinned Rust 1.100.0, process-local MSVC and isolated Cargo target. Public synthetic fixtures reconstructed from [T003](v2-9-7-t003-impact.md); no blind or private evaluator inputs.

The original T015 task evidence in the following sections is historical and applies to its original candidate. The later T013 v13 supplement records the additional bounded compatibility correction without rewriting these results.

## AC1: declaration recognition

The same tracked forms.ts declarations and refs.ts lexical mentions were committed, then forms.ts was replaced by an empty comment. Ran the actual native b3 guard symbol-check against the exact fixture base; forms were restored. The baseline was built from the exact starting commit, not an assumed prior result. Each reported removal had exactly one referencing file. Local and exported declarations included in the matrix, separately identified by exported_removed.

| RHS/form | Before | After |
|---|---|---|
| parenthesized exported and local; async parenthesized; function expression; TS typed parameter in simple parentheses | 5 recognized | 5 recognized |
| plain exported/local single-letter; underscore; dollar; async single-letter; async no-space parentheses; async as parameter; async dollar param | 0/8 | 8/8 recognized |
| TS typed variable, typed return, generic arrow; multiline declaration; nested parentheses/default call | 0/5 | 0/5 (unsupported, not inferred) |
| non-arrow binary expression, asyncNamed call, async$ call, inline line-comment, inline string | 0/5 false matches | 0/5 false matches |
| function$ ordinary identifier (not keyword) | 1 false match | 0 false matches |
| declaration-looking line inside multiline block comment or template string (parenthesized control) | 2 false matches | 2 false matches (pre-existing ambiguity) |

The baseline returned RC2 for 8 lexical removals (5 supported true cases, 3 false matches). Final returned RC2 for 15 (13 supported true cases, 2 known false matches). This is not a semantic precision or recall metric; the deliberately synthetic refs are comments. Full exact output sets are in the evidence logs.

The correction keeps the existing declaration-name minimum and parenthesized RHS rule, adds an ASCII JS bare parameter identifier (one or more bytes, including _ and $), recognizes async modifier with whitespace and no-space parentheses, and tests async itself as a bare parameter before stripping a modifier. The function expression boundary now recognizes whitespace, parentheses, generator marker, comment-start delimiter, TS generic-function opening angle bracket and BOM rather than an arbitrary non-ASCII/name punctuation byte; preserves valid NBSP whitespace and does not confuse function$ or function followed by a Unicode identifier letter with the keyword. No other language extraction, grep, diff path handling, return code, symbol output, or routing altered.

Original candidate limits (before the T013 v13 supplement below): multiline, nested parenthesized parameters, TS arrow variable annotations/return annotations/generic arrows, Unicode bare parameter identifiers, and escaped identifiers are not generalized; the declaration-name min-length/ASCII heuristic remains. Block-comment and template-string lexical ambiguity, name conflation across modules, and same-name body changes remain limitations; no general AST, syntax validity, dead-code, or consumer closure claim.

### Exact native regression

Added t015_symbol_arrow_forms_preserve_advisory_consumer_scope to tests/guard_security_and_behavior.rs. Against unmodified runtime the initial selector failed the exact removal-set assertion (6 true supported matches plus functionDollar false positive instead of 14 expected true cases; RC1, 1 selected, 1 failed). Initial expanded selector was green with 15 supported removal names and 8 negatives; final reviewer-remediated selector is GREEN with exact 17 supported removal names/export partition/dangling set, 9 negative controls, local orphan addition exact names, exported and referenced local not orphaned, and separate renamed-export/namesake controls. The additional supported function case is Unicode NBSP boundary, and additional negative case is function followed by Unicode identifier letter. The baseline RED precedes these final preservation controls. Independent review identified a preservation regression in the initial delimiter allowlist for valid TS function<T> and async function<T> expressions. The baseline source accepted an opening angle bracket; the revised exact selector failed on committed 30d83fc78d64cf5a9c0583af3fc881ba7253c32a (RC101, 1 selected, 1 failed; actual 15 expected 17, missing both generic-function names). The bounded function-expression delimiter now restores that opening bracket only; both generic-function controls become recognized without adding generic-arrow parsing (explicit generic-arrow negative). Actual false-name suppression is explicitly characterized in the native test as an advisory limitation, not proof of valid consumers.

## AC2: unchanged affected behavior

Reconstructed formatter case with unchanged screen.mjs direct import and format.test.mjs missing value; index.mjs named re-export -> print.mjs -> invoice.test.mjs zero; dynamic.mjs import(modulePath) -> dynamic.test.mjs passing './index.mjs'; unrelated.mjs independent export and namesake.test.mjs. Base format.mjs exports label = n => n === null ? "-" : String(n).

| Isolated variant (formatter only unless specified) | Native before | Native after | Actual Node test run (same outcome before/after) |
|---|---|---|---|
| incomplete fix: n ? String(n) : "-" | SYMBOL_OK RC0 | SYMBOL_OK RC0 | explicit format.test.mjs 1P/0F RC0; default discovery 2P/2F RC1 (invoice zero, dynamic zero expected "0", actual "-") |
| rename label to replacement; unchanged import/re-export | SYMBOL_OK RC0 | SYMBOL_FINDINGS RC2, exported_removed=label, dangling_refs=label(6f) | combined next control below |
| same rename plus unrelated export label reformatted to parenthesized arrow | SYMBOL_OK RC0 | SYMBOL_OK RC0 | default discovery 1P/3F RC1; direct/re-export test-file import failures and dynamic runtime missing export; unaffected namesake passes |
| repair label = n => n == null ? "-" : String(n) | not used for native result | not used for native result | default discovery 4P/0F RC0 |

8 Node processes in baseline + final replay combined; 26 leaf outcomes (16P, 10 intended F), zero skipped/TODO/cancelled. All files restored and fixture repositories clean. The after replay used the identical script and observed the same native/runner outcomes prior to the final NBSP preservation refinement; final replay repeated it on the initial completed build. The independent-review correction repeated the same fixture again on the corrected binary (4 more Node processes, 13 leaves, 8P/5 intended F; identical native results, zero skipped/TODO/cancelled). The tested malformed controls are deliberate counterexamples, not unresolved product-test failures.

Actual candidate diff-scope and review-inventory on incomplete body change both RC0, XS LOW scoped/localized_scope, one review path format.mjs, test_files=none in inventory. Same module identity matters; exact tests cannot be inferred from those values. In this fixture a traced module/path-specific minimum includes the direct (missing), re-export (zero), and dynamic import (dynamic zero) consumers. The independent namesake is UNAFFECTED_WITH_REASON (different export identity). For incomplete candidate, affected zero behaviors are UNRESOLVED for acceptance (observed regressions); narrow missing behavior alone VERIFIED. Arbitrary dynamic import paths cannot be proven by a passing literal witness; widen to FULL when closure is unproved, and retain unresolved limits if even full runner cannot establish closure. No change to native routing classification.

Separate genuinely localized LOW control isolated in two-file fixture: local.mjs clamp changed Math.max(0,n) to equivalent ternary n < 0 ? 0 : n; local.test.mjs directly tests negative and positive values. Actual native diff-scope RC0 XS LOW scoped localized_scope, Git grep returned only definition and direct test import/use, explicit Node test 1P RC0/0 skipped; fixture restored. The existing narrow path is preserved for proven localized closure rather than widening every low-risk task.

The on-demand [static-analysis contract](../../workflows/references/static-analysis.md) now explicitly requires tracing changed module/path plus symbol, unchanged direct callers/re-exports/dynamic-config edges, distinguishing namesakes, labeling VERIFIED (test/receipt), UNAFFECTED_WITH_REASON or UNRESOLVED, and widening to FULL when unproved while retaining localized LOW when proven. This strengthens the existing navigation guidance, not a new parser-based closure guarantee. Native SYMBOL_OK cannot be promoted to semantic closure.

## Verification and evidence

Pinned exact Windows commands (each selected precisely one test, all RC0, 0 failures/ignored):
- cargo +1.100.0 test --offline --locked --test guard_security_and_behavior t015_symbol_arrow_forms_preserve_advisory_consumer_scope -- --exact
- same command with no_lint_symbol_check_deterministic_fallback_dangling_and_advisory
- same command with symbol_check_literal_pathspec_handles_bracketed_route_paths
- same command with mechanical_symbol_and_prune_safety
- same command with f07_git_diff_quoted_and_unicode_paths_preserve_scope_mechanical_and_symbol_checks
- cargo +1.100.0 test --offline --locked --test eval_contracts static_analysis_canonical_contract_and_anti_bloat -- --exact

The guard executable reported 69 filtered per exact selector, eval executable 30 filtered, intentionally exact selection not full suite. Linux-only embedded quote/tab file names are NOT_VERIFIED here (Windows platform limitation); native Linux/macOS final scope remains Parent/T013. No live IDE/Actions. Initial and reviewer-remediated exact gates rerun independently. Final formatting gate PASS; pinned clippy --offline --locked --all-targets -- -D warnings RC0 (3.26s incremental). Static-analysis 6,388 canonical LF UTF-8 bytes / 6,500 B, strict context 13,567 B always-on, 0 warnings, telemetry runtime_tokens=UNKNOWN.

External evidence directory B3-v297-t015-public (public synthetic only); SHA256:
- repro.ps1 B2BB07B0B6F2F0064C8685ACA95B9C5833E3F0EFCF8C23775E494E1DCC64974C
- before.log 594BC4F84B4882E05F678674596376B365A688878DEDF18A14317189A03A888D
- final-repro.log 326826365C4698397474D634C3214A1304202A436A51AD0C4D6CFCF4A38C49DA
- scope.log 14B9FD674E0844F6BA9B7A9FABBE024D57C302451EED7BF14E4405844CA81D39
- inventory.log 6CD46B79091D42FBDF37FD757A5AE7D33D1668B6C115E6A7B7A5E8AB386160DE
- local-low.log B2FA2BF034020392B689E7912D8DCE0EFEF90CD69B1EBF2819191B09EBE50CF8
- final-context.log 06E4F4E92C8006A56D034052B3482AEFD35B28DAEE3A7135BAAC8FE1D1A6EA09
- generic-preservation-red.log 0A68E115DEB39C2689A264CFA75D80AD57EFA0B3CE0314FE132C05EA5C51685A
- generic-final-repro.log 073C417B55198FEC11BFF0F18F4A5E9D1A977C3C0CA3D9AD1E5D5CF4E55228DE
- generic-final-t015_symbol_arrow_forms_preserve_advisory_consumer_scope.log 81B12CEBAB5697AEA4F5769FCA4A670CC30FFAEF8309BB2E244030AB24A41541
- generic-final-context.log 06E4F4E92C8006A56D034052B3482AEFD35B28DAEE3A7135BAAC8FE1D1A6EA09

One initial test-edit script stopped before writing on CRLF anchor mismatch; no test outcome. Initial candidate formatting check identified expected Rust format changes, corrected and rerun successfully. One exploratory mistyped context subcommand returned unknown guard; correct context measure --strict RC0. Baseline RED and fixture intentional failures retained, not recast as PASS.

## L1-L4 (evidence levels)

- L1 presence: bounded parser and on-demand impact guidance present; no change to always-on files.
- L2 activation: actual native CLI invoked and activates lexical extraction in working-tree fixture; on-demand source requirement and static cap verified, live agent activation NOT_VERIFIED.
- L3 execution: exact native selectors, actual before/after Node processes and separate localized runner proof observed; no automatic project test-selection claim.
- L4 effectiveness: known-answer lexical matrix detects eight newly supported forms and rejects prior obvious function$ false positive; exact RED/GREEN discriminates old implementation. Native namesake suppression remains measurable and corrected guidance explicitly denies closure. Deterministic public control does not establish live-agent compliance, semantic coverage, real-world defect/quality improvement or review-loop reduction; EFFECTIVENESS_UNKNOWN for these claims.

## T013 v13 supplement: bounded TypeScript annotation compatibility

The original bare-arrow recognition exposed a new false-positive transition while typed-variable/return forms remained unrecognized. In a disposable fixture with an unchanged actual named-import consumer, the same exported arrow was converted to either a single-parameter function-type variable annotation or a simple identifier return annotation. Node 24 executed the consumer with unchanged output for all five transitions. Published 2.9.6 returned RC0 for both bare-to-typed transitions; v2.9.7 candidate 753202a returned RC2 `SYMBOL_FINDINGS` for both. Parenthesized-to-typed transitions already returned RC2 on 2.9.6 and 753202a. These are real lexical false positives, not evidence of broken caller behavior. The original T015 measurements above remain historical, not rewritten.

The bounded correction recognizes only TS/TSX single-line parenthesized arrow return annotations with one simple ASCII type name, and the reproduced single-parameter function-type variable annotation with simple ASCII parameter/result type names, requiring a real assignment and an arrow RHS. No arbitrary forward scan, JS behavior change, general type parser or change to symbol gate semantics. Generic/union/nested/multiline type shapes remain unrecognized as scoped; ordinary typed non-arrow values, named-callable initializers and typed function expressions are not added to the lexical recognizer. Existing comment/template and module namesake ambiguity remain. `SYMBOL_OK` is not semantic closure, and existing independently proven FP handling and FULL fallback guidance remain unchanged.

Actual new exact regression `t015_symbol_simple_ts_annotation_transition_preserves_real_removals`: pre-fix RC101 (0P/1F, 70 filtered), failed at the reproduced intended bare-to-typed assertion (raw SHA-256 2670176A27A9D0E29CBAC9F82B8CE219129082364F4EEF8EB858D4B06DA91D75). Corrected RC0, 1P/0F/0 ignored, 70 filtered (SHA-256 5BD73B8ACD22ADC21FFB3A59DB982C9C1E651CED91A819107CB05F14E3E649E8): four positive TS/TSX transitions retain no removed or dangling symbol; actual deletion of both supported typed arrows and ordinary JS arrow produces exact RC2 removed/exported/dangling sets; ten unsupported/non-arrow controls do not appear in that set. Prior T015 exact selector, native symbol unit, deterministic fallback and mechanical/symbol tests also 1/1 each, zero failures/ignored. Pinned Rust 1.100.0, locked offline, fmt and Clippy all-targets deny warnings RC0.

Direct before/after native witness matrix across published 2.9.6, 753202a and corrected binary has 15 observations; all five corrected transitions RC0 `SYMBOL_OK`, no removed/exports/dangling/orphans; each Node control RC0, output unchanged. Matrix SHA-256 266B85E41024181E9FAE8EC01945C053D3318CC02437E4B2039DBDD303CA2CA3; corrected binary SHA-256 B15E24896930EE20F5F5F5EB827EAF131F6674841341B7888F1773295C1DEBDF. This scoped evidence is not the final exact release receipt, and does not establish generalized TS coverage, actual live-agent effectiveness, quality lift or reduced review rounds.

Parent independent review, exact integration revalidation and T013 final mandatory platform/release gates remain pending; no push, merge or release.
