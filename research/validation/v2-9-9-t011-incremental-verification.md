# v2.9.9 T011 — Incremental verification and freshness

## Finding, evidence and disposition

Baseline: `e94b7c68071cc5a15c6d674753af7ee2bc28d902`, tree
`ddeb83ac95785e3c64d042f7032d6d150256b10f`. Final tested source/test tree
before this evidence-only report: `b2c05c77fc1ecdcbf9f5d11304767f98d2ea5748`.

The existing native manifest classifier and its separate Git pathspec list
recognized `.cargo/config.toml`, but omitted Cargo's extensionless legacy
`.cargo/config`. This matters independently of the changed source path:
Cargo reads that configuration before executing metadata/check/build.
A read-only scope audit found that committed effective manifests use the
classifier, while scoped working-tree/index/untracked input collection
uses the Git pathspecs. Both must recognize the same actual config.

Actual isolated Cargo commands (no dependencies, no network, no compilation)
confirmed both pinned Cargo 1.100.0 and MSRV Cargo 1.75.0 read the legacy
file. With valid TOML, invalid TOML, then restored valid TOML, each toolchain
returned RC 0/101/0. The newer Cargo warns that the name is deprecated, but
still consumes it; older Cargo consumes it without that warning.

Native RED on unchanged production: a scoped receipt over unchanged
`src/lib.rs` for real Cargo metadata was initially valid. After mutating
legacy config to invalid TOML, the direct same Cargo command failed, yet
native verify-check returned `VERIFY_VALID` RC0 instead of STALE RC2.
This is a demonstrated missed input invalidation, not just lexical suspicion.

## Smallest correction

Extend `src/guard/verify.rs::is_dependency_or_config_manifest` and
`manifest_git_pathspecs` to cover exactly root/nested `.cargo/config`,
using the same normalization and case handling as the existing TOML config
name. No generic basename matching. Existing scope classification consumes
this predicate, therefore `diff-scope` correctly escalates to full for the
config change without modifying scope rules. Existing receipt fingerprinting,
dirty/index detection, native reuse and freshness contracts consume the same
inventory; no new dependency inference, cache, selector, or schema.

The new native integration control uses real Cargo metadata, confirms the
invalid config makes prior receipt STALE, explicit reuse executes and FAILs
(not REUSED), and restoration executes successfully. Nested untracked,
staged/unstaged, committed, rename to modern config and deletion invalidate
the receipt. A non-Cargo `src/other/config` path keeps the unrelated scoped
receipt VALID and reusable. Existing matcher tests independently cover
root/nested, normalized case, modern config and unrelated name negatives.
No fingerprint or freshness bypass.

Read-set boundary: existing `check_freshness_with_snapshot` and standalone
freshness guard committed watched paths and read-only dirty inputs; the
existing reused-read provenance checks protect known consumer/dependency
inputs. Lexical symbol repair guidance remains advisory. Unknown closure
still requires applicable FULL verification; neither this change nor FULL
proves arbitrary implicit inputs were discovered. Git-ignored arbitrary
inputs, external/ancestor/CARGO_HOME Cargo config or toolchain dependencies
outside the observed repository are inherited limitations, not a new
guarantee. Only existing supported native identity (including the known
special ignored B3 config contract) is preserved. If closure cannot be
proved, don't carry prior approval or silently reuse. No generic selector.

## Actual Windows verification

Rust 1.100.0 offline/locked, single private incremental target, two build
jobs maximum. Cargo 1.75.0 metadata characterization is not a B3 MSRV build.

| Native test command or exact selectors | RC | Result | Test duration |
| --- | ---: | --- | ---: |
| `cargo +1.100.0 test --locked --offline --test guard_security_and_behavior -- --exact v299_t011_extensionless_cargo_config_invalidates_native_receipts --test-threads=1` at unchanged production | 101 | 0P/1F/73 filtered: expected RED, actual VERIFY_VALID instead of STALE | 3.84s |
| Same corrected command with exact `f13_delta_manifest_lockfile_and_contract_changes_preserve_full_verify_scope`, `verify_run_input_stability_timeout_redaction_and_consumers` | 0 | 3P/0F/71 filtered | 41.72s |
| `cargo +1.100.0 test --locked --offline --lib -- --exact` with the five selectors listed below, one thread | 101 | 4P/1F/232 filtered; exact existing pathspec cardinality assertion expected 85, actual 86 | 20.44s |
| Same lib command, exact `guard::verify::tests::manifest_git_pathspecs_contains_all_exact_glob_and_ext_patterns`, one thread, after correction of cardinality test only | 0 | 1P/0F/236 filtered | 0.00s |
| `cargo +1.100.0 test --locked --offline --test native_core_behaviors -- --exact v25_f01_f02_xs_low_full_escalation_and_scoped_manifest_ignored_cfg_freshness v25_verify_scope_cli_doc_boundary_reviewer_instruction_and_reuse_freshness --test-threads=1` | 0 | 2P/0F/32 filtered | 32.21s |
| `cargo +1.100.0 clippy --locked --offline --lib --bin b3 --test guard_security_and_behavior -- -D warnings` | 0 | warnings denied | 20.79s |
| `cargo +1.100.0 fmt --all -- --check` | 0 | PASS | not measured |

Unit selectors (4 unchanged passing controls, 1 cardinality correction):
- `guard::freshness::tests::snapshot_freshness_matches_standalone_and_populates_caches`
- `guard::verify::tests::manifest_matcher_accepts_exact_lint_and_analyzer_configs`
- `guard::verify::tests::manifest_matcher_rejects_non_manifest_files`
- `guard::verify::tests::manifest_git_pathspecs_contains_all_exact_glob_and_ext_patterns`
- `guard::verify::tests::verify_receipt_with_maps_matches_standalone_on_all_and_scoped_with_manifests`

The intermediate unit failure is retained: after adding exactly one required
pathspec, the old fixed cardinality expectation increased from 7 to 8
special paths (total 85 to 86), and the exact new path assertion remains.
The corrected expectation does not weaken equality or omit any member.
Only that affected unit selector was rerun; runtime source and all other
test bodies remained unchanged from prior passing scopes. No claim of a
single first-pass all-green run or final integration proof.

Independent metadata command: `cargo +<1.100.0|1.75.0> metadata --locked --offline --no-deps --format-version 1`;
valid/invalid/restored RC 0/101/0 on each. Newer Cargo deprecation warning
retained, invalid stderr explicitly identifies TOML parse failure.
Raw logs retained in the T011 evidence bundle, 24 files. Manifest SHA-256
`A25E9806267B551DF54D946B63472D5653AEF588E5FDAF590FD00C7022884C12`.
Representative stdout hashes:
RED `DF824ACE6DA2ADE12DE2D797B777B993E70C64AA6A935F56E4376646E40567AD`,
GREEN `B311825D62EF36A90D5453A2CD8258A8B4FCFB7F265060DBEE6868671C7119C9`,
unit first run `9C5624F19C4F5DB9344CC6BC27BBA2118A5C11EA423F7BE1E0E55D7E9565F1F8`,
corrected cardinality `681B9E0E0B49D6798E9BB07F701FD66A7F8600539F2CD1F1E7513F5A77DA8F9E`,
native-core `ACADCFCFC1C3AB102C2821476F934361CA0100D30B06DE37DA789B61CA2A845A`.

No campaign/ledger mutation, no duplicate full suite, no additional
runtime dependency and no full/exact integrated candidate or platform
readiness claim. This is a targeted verified invalidation correction.
