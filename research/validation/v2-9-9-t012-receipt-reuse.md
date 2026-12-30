# v2.9.9 T012 — Safe completed receipt reuse

## Baseline and motivation

Baseline 6aa7078dd5f93e10559f1d9e9454c71193a3fcd8, tree
d4be3af15a693af80c6604f7c4e72bf25e32aed3. Final tested source/test
tree before this evidence-only report: d922a06901f2b94b5c356172ec1e80f4ac269589.
All work is isolated; no actual campaign state or ledger mutation.

The existing native reuse contract already validates current command, selected
environment, scope/read-set/target tree, required-case proof and dispatch
provenance. Auto-discovery is intentionally limited to non-link receipt
siblings, while explicit authorized CSV candidates can be in other locations.
Do not broaden discovery or infer arbitrary dependency/runner equality.

A new disposable Windows CLI probe used the already compiled exact same
production source: diff from T011 ec2b4024e8b36eab93c9ae5acbe79e5466f63dec
to T012 baseline changed only an unrelated T018 report; source/build/test
blobs were identical. Observed native binary SHA-256
6583A538269BC02CA16031E5128F89E223F2575080A1BBE2AF8A97643290A6C0.
The real shell command appended an external marker and emitted structured
result evidence for a disposable checked-in test. The synthetic runner is
a deterministic proof-format fixture, not an assertion of actual framework
test quality.

| Windows baseline native observation | RC / status | Actual command marker |
| --- | --- | ---: |
| fresh, current verify-check | 0 PASS, 0 VALID | 0→1, unchanged |
| self, sibling auto, explicit CSV, unrelated edit | 0 REUSED each | all stay 1 |
| nested auto outside sibling directory | 0 PASS | 1→2 |
| explicit authorized nested CSV | 0 REUSED | 2→2 |
| malformed explicit candidate | 0 fresh PASS | 2→3 |
| missing required case | 1 UNPROVEN | 3→4 |
| changed selected environment (NODE_ENV) | 0 fresh PASS | 4→5 |
| changed command identity | 0 fresh PASS | 5→6 |
| **incompatible explicit parser** | **0 REUSED (unexpected)** | **6→6** |
| same command, incompatible parser, no reuse | 1 UNPROVEN (missing_event_type) | 6→7 |
| stale changed scoped input check | 2 STALE | 7→7 |
| actual failed command, repeat from failed receipt | 1 FAIL each (child RC7) | 7→8→9 |
| actual incomplete report, repeat from UNPROVEN receipt | 1 UNPROVEN each | 9→10→11 |
| restored input | 0 fresh PASS | 11→12 |
| committed changed input check, explicit old candidate | 2 STALE, 0 fresh PASS | 12→12→13 |

22 observed checks, 13 actual command executions; five legitimate avoided
executions in this fixture (self/auto/CSV/unrelated/explicit nested CSV).
One nested auto miss is explained by documented sibling-only discovery;
the existing explicit native candidate avoids it. No broad discovery
optimization warranted. An extra apparent avoided execution was false
reuse, not a legitimate performance gain. Two additional baseline raw
destination controls both wrongly returned REUSED RC0 without execution:
a safe absent explicit results file stayed absent; an unsafe repo-internal
path bypassed the existing path validation (its bytes were unchanged).
Markers stayed 13.

## Confirmed correction

1. An explicitly requested parser is part of the proof obligation.
   On baseline the neutral report was accepted using b3-test-results-v1;
   the receipt's proven_cases_format was the runner label, not the parser.
   The exact same command/case with requested node-test-events was wrongly
   accepted via reuse despite failing actual requested parsing. Preserve
   the existing runner label. Add optional native-produced canonical
   proven_cases_parser metadata to the existing receipt format only for
   successfully proven native case results. Validation rejects invalid or
   noncanonical metadata, metadata without PASS proven cases, and Node
   parser metadata inconsistent with the fixed Node label. Copy validated
   provenance when reusing. When a parser is explicitly required, decline
   reuse if missing, invalid, or mismatched, and execute under the actual
   requested parser. Canonicalized parser spelling/case aliases reuse.
   Legacy receipts remain inspectable, and case-proof-only reuse still
   works when no parser is explicitly required. No schema-version/CLI/role
   changes.
2. An explicit --test-results-file requires a real raw artifact. Skip
   completed reuse in that case, preserving destination ownership and
   existing active claim behavior. The existing native path validation
   and exclusive file lock execute before any prior destination evidence
   invalidation; the normal runner writes and native parser reads the
   actual artifact. Safe path writes fresh evidence; invalid paths fail
   without mutating prior receipt or repository input. No synthetic file
   reconstruction or broadened output authority.

This adds no generalized provenance/authentication subsystem. Parser
metadata is generated from the native typed parser after actual successful
case evaluation, not a caller-supplied receipt field; trusted native receipt
writer/state ownership, existing repository/attempt/read-set and case-hash
integrity remain the trust boundary. It is not cryptographic attestation
against arbitrary edits by an already authorized state writer. Do not
accept proof from an untrusted receipt store. External runner binary
version/bytes or arbitrary environment variables are not automatically
attested by historical completed receipts; supported command/environment,
case/parser and read-tree identities plus explicit closure remain mandatory.
Actual command drift and selected env drift were observed; unproven external
runner equivalence is not inferred. T005/T009 ownership remains separate
from completed reuse; no stale PID reclaim, arbitrary retry or readiness
waiver. T011 manifest invalidation remains unchanged.

## Windows verification observed before disconnect

Baseline source-identical prebuilt targeted integration selectors
adaptive_verify_reuse_scope_all_and_invalidation,
verify_run_reuse_interruption_write_failure_and_env_provenance,
v292_required_case_proof_portable_b3_schema_and_disambiguation,
v292_r1_scoped_receipt_must_track_its_required_test executed 4/4 PASS
(RC0, 70 filtered, 26.09s). Direct lib selectors
guard::verify::tests::pr115_f02_first_reuse_rejects_stale_fresh_source_read_dep
and guard::verify::tests::ia11_reused_read_paths_freshness_enforced_across_consumers
executed 2/2 PASS (RC0, 235 filtered, 32.34s).

| Exact selected command/scope (Rust1.100.0, offline/locked) | RC | Observed |
| --- | ---: | --- |
| cargo +1.100.0 test --locked --offline --lib --test guard_security_and_behavior -- --exact (nine selectors below) --test-threads=1 | 101 overall | lib 3P/0F/235 filtered (36.29s); integration 5P/1F/69 filtered (44.53s); new fixture empty report |
| Same corrected production, accidental unchanged exact fixture retry after text patch did not match formatted source | 101 | 0P/1F/74 filtered (2.58s); same fixture failure |
| After verified fixture-only correction, cargo +1.100.0 test --locked --offline --test guard_security_and_behavior -- --exact v299_t012_explicit_parser_and_results_path_reuse_contract --test-threads=1 | 0 | 1P/0F/74 filtered (6.96s) |
| cargo +1.100.0 clippy --locked --offline --lib --bin b3 --test guard_security_and_behavior -- -D warnings | 0 | 9.24s |
| cargo +1.100.0 fmt --all -- --check and staged diff check | 0 | PASS |

Exact nine selectors:

- guard::verify::tests::ia11_reused_read_paths_freshness_enforced_across_consumers
- guard::verify::tests::pr115_f02_first_reuse_rejects_stale_fresh_source_read_dep
- guard::verify::tests::v299_t012_cancelled_dispatch_receipt_cannot_supply_completed_reuse
- adaptive_verify_reuse_scope_all_and_invalidation
- v292_r1_scoped_receipt_must_track_its_required_test
- v292_required_case_proof_portable_b3_schema_and_disambiguation
- v299_t005_equivalent_execution_ownership_signal_barrier
- v299_t012_explicit_parser_and_results_path_reuse_contract
- verify_run_reuse_interruption_write_failure_and_env_provenance

The marker fixture initially (and the unchanged accidental retry) failed
correctly with empty_results_stream because the standalone Windows counter
helper exits before writing the report. Retain this construction failure;
do not attribute it to production. Replaced only the fixture command with
a marker append that does not exit and added a legacy proof-only positive;
the exact selector then passed. Production and all other test bodies
remained unchanged. Final actual marker assertions: fresh 1; canonical
alias reuse stays 1; incompatible parser executes then UNPROVEN→2;
legacy no-explicit-parser proof reuse stays 2; legacy explicit parser
fallback→3; invalid/mismatched metadata fallback→4; safe explicit file
fresh proof→5; unsafe repo-internal result request fails without prior
receipt/input mutation or extra marker (5). Legacy receipt bytes
preserved. Native canceled dispatch control creates a real PASS receipt
while active, host-confirmed canceled outcome prevents verify-check and
cross-run reuse, and fresh destination executes without modifying canceled
source. Nine distinct targeted controls observed PASS after fixture
correction, not a first-pass all-green or full integration suite.

Observed Windows manifest (91 entries, including baseline fixture commands,
matrix/markers, disposable receipts/logs and correction history):
EA2915531F16E668348A8E17B89309423EF5792C81DE1655F3092B9523EE52B2.
Observed matrix SHA 853863989C38162B601A1E3E2F64780F425F705FF367D91861EA087DA5D7CEA1;
explicit paths 73EF44249D9793A6691F9B907FF2DD58280B29B2733631F43D1D78E341060C0C;
corrected first-run stdout FA2A201E1C928AEF51C7337A6EFA9F93A92B6DA8DB23B251E107E11627532E94;
accidental unchanged retry 2444BA88324FE6EC98407C5B075EEA5F07B8B12FA08BD95988B814B132D9E4BA;
final exact fixture 745457372ADA91045026B498A1A777602DDD114E89CE4F265E82FF0A972077EE.

The Windows host became unavailable after successful staging, evidence
manifest generation and lint, before this report/commit completed. These
are observed tool results and hash identities, not an independently
re-accessed Windows archive. Preserve Windows original worktree and raw
evidence unchanged; independently recheck the manifest on reconnect.
WINDOWS_RAW_ARCHIVE_INDEPENDENT_RECHECK_PENDING.

## Exact-source recovery and distinct Linux verification

On the cloud host, a clean independent clone of the previously verified
remote baseline 6aa7078 was used. Replayed only the original visible
literal source/test edits (including the final fixture-only correction)
and pinned Rustfmt 1.11.0-stable (0ef1bc3860 2026-11-09); only
src/guard/verify.rs and tests/guard_security_and_behavior.rs were staged.
Git write-tree exactly matched the already observed Windows staged tree
d922a06901f2b94b5c356172ec1e80f4ac269589. This is a cryptographic source
identity match, not a reconstruction assumed to be equivalent.
Staged diff check passed; no untracked source approximation.

Distinct targeted Linux x86_64 test command using the recovered exact tree,
Rust 1.100.0 (0ef1bc386 2026-11-09), Cargo 1.100.0 (3acc79c0c 2026-11-05),
private Cargo target, max 2 build jobs:

    cargo test --locked --offline --lib --test guard_security_and_behavior -- --exact v299_t012_explicit_parser_and_results_path_reuse_contract guard::verify::tests::v299_t012_cancelled_dispatch_receipt_cannot_supply_completed_reuse v292_required_case_proof_portable_b3_schema_and_disambiguation guard::verify::tests::pr115_f02_first_reuse_rejects_stale_fresh_source_read_dep --test-threads=1

Actual RC0: lib 2P/0F/240 filtered (2.24s), integration 2P/0F/75 filtered
(3.23s), wall 1m31.142s including 1m25s build. Initial invocation RC127
was an unavailable /usr/bin/time helper before Cargo executed; preserved
separate logs and used shell timing, with no test duplicate.

Durable cloud archive V299-T012-d922a069-cloud-recovery.tar.gz:
SHA-256 6ecbdad782171462f430f66fd10d2ba32ffb7b418392ee78e1470779ccef8e15.
Manifest SHA-256 2c80510bbab850553de3f89ffb5c98484c96ecd08163eb0ec8bbbe2a87daa191.
Nine entries locally verified, including exact recovered source patch,
command, identity, Linux RC/raw stdout/stderr and pre-test helper failure.
Archive is retained in the project's private evidence handoff; this is
not a replacement or fabricated archive of Windows raw logs.

No duplicate full suite, runtime dependencies, unsupported speedup or
final-candidate readiness claim. Existing legitimate reusable evidence
is preserved; incorrect skipped execution is not optimization.
