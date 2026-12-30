# v2.9.9 T009 — Verification ownership coordination

## Scope and disposition

Baseline: accepted cumulative T005/T006/T007/T008 commit
`e4e828d4d0f2e8e6a371a40e7a80ded465c81dc3`, tree
`ef9b0fba6653abe62d55a56b5307a4da2474679f`. Tested implementation and
workflow tree (before this evidence-only report): `76093ac7c6501bec879280c22df1e07d1080bf3f`.
Standalone isolated worktree; no campaign or historical ledger mutation.

The existing T005 reservation prevents equivalent run-local auto-reuse
requests from executing concurrently, but its leaf was absent from lifecycle
snapshots and readiness observations. The baseline native RED observed a
valid-format stranded reservation while run-check returned RC0, RUN_OK,
unproven=0, and eligible=T001. This is a visibility gap, not a defect in the
T005 execution claim or proof that an actual owner was live.

## Native change

- Reuse the same T005 claim token grammar for read-only inspection of direct
  run-root reservation leaves. Require the canonical 64-lower-hex claim
  name, bounded small non-link content, and safe directory/path. Cap claim
  inventory at 4096. Malformed, unreadable, changed-during-inspection, or
  unsafe material fails closed; never remove or rewrite it.
- Include sorted key/token-digest observations in both run snapshot stamps.
  The digest is internal consistency material, not a receipt or process
  identity. Same-length changed token, appearance, and disappearance alter
  the snapshot; existing snapshot change handling remains authoritative.
- A stable observed reservation contributes run-level unproven attention
  `verification-coordination:RUNNING_OR_ABANDONED` to the existing
  run-check/resume renderer. It blocks run readiness, not unrelated exact
  receipt validity. No new receipt schema, slash command, lifecycle scheduler,
  PID lookup/reclamation, invented task association, or acceptance proof.
- Preserve independent execution identities and existing exact completed
  native reuse. The Parent waits/inspects within a bounded host observation
  window, checks actual owner terminal state, and verifies the exact receipt
  contract before reuse. Claim absence alone does not authorize another run.
  Explicit cancellation, stale/mismatched/failed/unproven results remain
  distinct and non-reusable. Unknown abandoned claims require explicit
  recovery; no automatic expiry or retry.

The reservation is inherently RUNNING_OR_ABANDONED; only the host can confirm
a live owner. Snapshot comparison is observational (not an ABA detector or
transaction lock across all host actions). A concurrent incomplete publish or
deletion may produce a conservative non-PASS read error; re-inspect within the
bounded window. No raw claim token/key is emitted. Very tight adaptive resume
packet budgets may omit optional evidence_attention under the existing packet
budget contract; RC2, reconcile_evidence and omission indication remain.
Inspect full run-check for the coordination marker. No packet limit changes.

## Actual native evidence (Windows, Rust 1.100.0, offline/locked)

Private incremental Cargo target, maximum two build jobs; no full suite.
Fixture owner is an actual native verify-run child, with explicit held
release barrier and finite safety deadline. The integration control checks
compact/JSON run-check and compact/JSON resume RC2 while the actual owner is
held, no receipt before release, owner success afterwards, disappearance of
attention, and exact native completed reuse. It also injects a disposable
stranded reservation (repeated read-only inspection without mutation) and
a malformed reservation (nonzero, preserved bytes). Unit controls exercise
creation, stable reinspection, same-length token replacement, malformed
content/name rejection, and removal.

| Command / exact selector(s) | RC | Actual result | Test duration |
| --- | ---: | --- | ---: |
| `cargo +1.100.0 test --locked --offline --test run_intelligence -- --exact v299_t009_active_claim_resume_visibility --test-threads=1` (baseline production, added witness only) | 101 | 0P/1F/180 filtered; expected RED at missing reservation visibility | 2.21s |
| Same integration command, corrected source, also exact `s07_concurrent_dispatch_safety_immutability_and_snapshot_stability`, `s28c_resume_packet_active_workers_completed_and_oversized_guards`, `s29c_resume_packet_task_blocker_and_stale_evidence` | 0 | 4P/0F/177 filtered | 32.61s |
| `cargo +1.100.0 test --locked --offline --lib -- --exact guard::runs::tests::v299_t009_claim_snapshot_detects_creation_change_and_removal guard::runs::tests::snapshot_stamp_detects_concurrent_checkpoint_modification --test-threads=1` | 0 | 2P/0F/235 filtered | 2.44s |
| `cargo +1.100.0 test --locked --offline --test guard_security_and_behavior -- --exact v299_t005_equivalent_execution_ownership_signal_barrier --test-threads=1` | 0 | 1P/0F/72 filtered | 15.52s |
| `cargo +1.100.0 clippy --locked --offline --lib --bin b3 --test run_intelligence --test guard_security_and_behavior -- -D warnings` | 0 | warnings denied | 11.63s |
| `cargo +1.100.0 fmt --all -- --check` | 0 | PASS | not measured |

Raw stdout/stderr preserved in the T009 evidence bundle (10 entries, manifest
SHA-256 `10C6FDC71E77F922EEAB1EE3B6DF286A1EF02D442AADE171D5C159B5A60DB082`).
RED stdout SHA-256 `36C7F16EEE20C00B99CB7962BC44C8770DC145C174158197A82F7A09198AB0D1`;
GREEN stdout `8733C3FEE99F0BFE744BB8AFB151B956E61A6147F214D84146AF3200EAFB181F`;
snapshot stdout `EB2C0DCE71641E97CA322332B82E8176433616C1752927091D18382F68FD93F7`;
T005 stdout `5A9D3075721F818B2D1D6D4EAFF09670DB78AE09FADA19843610AC7ECB3CAD77` (see manifest for authoritative hashes).

No full/exact-candidate, Linux, MSRV, packaging or formal campaign readiness
claim is made here. Verify them only at applicable final integration gates.
No actual autonomous scheduler, liveness, cancellation, or cross-host
recovery effectiveness has been demonstrated.

## Master Plan v7 reopened — native run-level claim retention

Exact accepted remediation parent `1fa227788fb1ee9c084bb0d4d79310691c810465` / tree `28fbf4af9fa4d19d3ba2b702720dac4e47e74ac9`; actual corrected tested pre-report tree `8e9815af339fac64295345c4614f669b58998b9e`. Fresh independent final source review found HIGH lifecycle retention defect. Reproduced before editing on exact source-equivalent original 2.9.9 native binary SHA256 `51d937e1bfcb193856daf420ae861282155778a1a6255fe52ae1c2ae7a40bc14`. No actual campaign state was touched.

### Actual independent reproduction and correction

Three separate disposable valid prior PASS/no-active-dispatch runs held actual verification processes at an explicit signal barrier. On original native authority:
- New-run replacement RC0 while held; subsequent prune --keep0 removed the owner directory and reservation; actual held owner terminal RC1, no receipt.
- Adopting alternative old run RC0 while held, replacing current; held owner terminal RC1/no receipt though original directory survived.
- Cross-namespace new-run RC0 admitted same-root work while held (owner terminal RC0 and receipt existed in this case; admission defect, not falsely claimed receipt loss).

First investigator setup failed before execution because task-owned receipt name required task ID; corrected only disposable neutral artifact name, retained raw first failure. Original reproduction raw SHA256 `3fe3b25150190edfa7dbc67e880df689ecd2616f1bcd977f3e3364c3dbfb06e3`, setup SHA256 `be383ee6948b4a98115e04b4dd0662207d3e49048b6ce32d28b9286ddb7f631a`.

Root cause: terminal/idle and owner-retention predicates examined dispatch/progress reservations but omitted existing native run-local verification claims; current replacement, target adoption, cross admission and pruning could therefore lose real owner lineage. The scoped implementation reuses existing safe bounded active_verification_claims observation; only empty successful observation permits idle cleanup, malformed/unreadable/nonempty retains. Explicit previous-current mutation refuses claim, target adoption with claim only idempotent exact explicit same owner (no rewrite), stale/ambiguous owner pointers retained. Cross-namespace admission uses the existing current pointer or safe progress root, never an invented task association. Known disjoint peer remains admissible; missing/unsafe identity and conflicting roots for a claimed run fail closed. Preserve no-claim behavior. Serialize only claim acquisition on existing short repo→namespace mutation locks so held claims and current replacement/adoption/prune admission cannot race across namespaces' check/write; release before actual verification command, terminal receipt publication still namespace-only. No PID liveness/age reclamation, no owner-task invention, no new scheduler, no auto-recovery or schema.

Actual same three corrected held scenarios: replacement RC1 and prune retained owner; alternative adoption RC1; cross-namespace RC1. All actual held owners terminal RC0 and receipt exists. Separate actual known-disjoint Git worktree cross-namespace admission RC0 while held, owner terminal PASS. Raw corrected same-scenario SHA256 `4de643a5e60e39e98ce43bc87317a27f19ac63c61972dc16b94b950b8a633bfb`, disjoint `c500bf25f30a6114ec22daf45436b30f186e288206f324f0a804e0907372658b`.

Independent sibling inspection uncovered three concrete ambiguity controls on successive corrected revisions; all disposable:
1. Legacy current pointer without explicit worktree_root plus valid abandoned claim: same-run resolve --set-current RC0 though owner identity ambiguous; pointer/claim bytes unchanged. Require safe explicit matching owner root for active no-op adoption, preserve normal no-claim legacy behavior. Raw SHA256 `e3312765ff7fa58fcb0643a7db557ebcb0bacc1ed10d547324177f4890525194`.
2. Relative-invalid current owner root plus valid abandoned claim: cross-namespace admission RC0, pointer/claim bytes unchanged. Require safe absolute recorded owner hint or fail closed; explicit same-owner predicate also validates original root. Raw SHA256 `c8e98ec5fe3b6565a4f1098268ba93ef10cc51ccbc3350ddbc8c0007fd089f64`.
3. Two native-key-shaped current pointers to one claimed run with distinct actual owner roots: original map iteration selected one arbitrary root and allowed cross admission RC0 for original owner/peer in separate fixtures; both pointers/claim preserved. Reject conflicting roots **only for retained claims/unsafe claim inspection**, leave ordinary no-claim owner-map behavior unchanged, no map redesign. Raw SHA256 `3f9dd9834fcc03e43ee8381961c320e5d8c23d197e34ebed6bd889a7dc26f247`.

### Native targeted RED/GREEN preservation

Linux Rust/Cargo1.100 pinned, offline locked private max2 build jobs, one test thread, no full suite. New `v299_t009_active_claim_retains_current_adoption_and_prune` baseline native RC101 cross namespace admitted held owner, 0P/1F, 186 filtered, actual compile1m20s. Raw SHA256 `8e37245636929fbecbaf3c6ce2c2dcfade39929ae430caa00005c0ff91079ebf`.

Actual first corrected selected tests RC0: guard_security_and_behavior1/1 (76 filtered, 3.83s), run_intelligence6/6 (181 filtered, 10.38s), compile34.22s; zero failed/ignored/measured. Exact selectors: v299_t005_equivalent_execution_ownership_signal_barrier, v299_t009_active_claim_resume_visibility, v299_t009_active_claim_retains_current_adoption_and_prune, pr102_prune_retains_active_dispatch_after_owner_disconnects, pr102_sibling_f03_contradictory_header_and_corrupt_dispatch_block_prune, pr102_r3_sibling_r302_cross_ns_unreconciled_owner_health_run_check_prune_and_reconciled_cleanup, pr102_r4_01_reassigned_task_blocks_stale_verification_across_lifecycle. This includes genuine owner/contender and existing ownership, stale reassignment, disconnection, namespace and malformed/prune protections. Raw SHA256 `bb153a56a8226d67b1e6acd18b5357bd1e885c5086a53770190411847c99a09f`.

For each subsequently reproduced sibling, only the affected new retention selector reran on corrected source: legacy+disjoint 1/1 (0.90s; compile26.96s), unsafe root 1/1 (0.74s; compile18.63s), final duplicate-root correction **1/1** (1.31s; compile18.00s), all RC0, 186 filtered, no failures/ignored/measured. Raw SHA256 respectively `32d51980c585b093a92242f3bfea42d536d1adf2117bbfd7a1eb15839d46a9d4`, `2a43886f02ebc29600f314ee799f5e5ecf127cd8b25652555c4f6db75a8239dd`, `01a9ce1c6d799ccf81d4d4cf9c63fee1315e67ffd9a1d9148a265e795e828ef1`.

Final selector actual held owner, idempotent exact current pointer bytes, same-root replacement/cross/adoption/prune blocked, known-disjoint peer admitted, legitimate owner terminal receipt; abandoned malformed/current and non-current retention, legacy/unsafe/duplicate owner negatives preserve original pointer/claim/receipt bytes; absent claim permits normal replacement and prune. Synthetic invalid-state fixtures are disposable only, not manual real recovery. Final exact native binary SHA256 `0f33870366acf0e7fa5f54f775ba221974865cc44bbae8461e692b6ae9b43f03`; fmt all check RC0, git diff check clean. Previous seven selected tests are historical corrected evidence, not additive final suite claim. No repeat of unaffected selectors or full benchmark.

Durable external archive SHA256 `6f6b5b00fd61cc4966cf43159b6ec4ef1f08e93a9203fa62f268d321093fd409`, 126/126 manifest checked, raw source patch, fixture state and all actual attempts preserved. No source changes outside paths/runs/verify and scoped run_intelligence test. No task association, PID/expiry cleanup, new command/dependency or always-on change. T025 matched historical metrics remain historical; fresh affected correctness witness is not a repeat benchmark or broader speed claim. Independent corrected review and final exact candidate gates mandatory. No real claim/ledger mutation or release authority.

### Final defensive owner-metadata review

A further independent architecture review of the corrected retention boundary identified an incomplete owner-metadata consistency invariant. For retained claims only, explicit safe original-root and native pointer-key agreement is required before normalization or owner-map aggregation. Missing or uncertain ownership cannot establish disjointness; ordinary no-claim legacy handling and safely absent runs remain unchanged. The same predicate applies to idempotent current-owner adoption. Existing duplicate-owner rejection, short lock ordering and terminal receipt authorization are preserved. This is run-owner metadata validation, not an assertion of worker execution or PID liveness. No additional exploitation reproduction was performed; validation is a benign metadata invariant unit test and the already-defined lifecycle regression.

Actual pinned Linux Rust 1.100 offline locked targeted tests on the amended source: `guard::runs::tests::v299_t009_claim_owner_metadata_requires_matching_safe_root --exact` RC0, 1/1 PASS, 242 filtered (0.19s test, 1m13s compile); `v299_t009_active_claim_retains_current_adoption_and_prune --exact` RC0, 1/1 PASS, 186 filtered (0.69s test, 22.49s compile). Zero fail, ignored or measured; no full suite. The earlier 7/7, three held-owner controls and subsequent exact results remain historical evidence, not additive results for this revision. The pure unit control validates ordinary consistent metadata and rejects missing, nonabsolute or unrecognized owner identity. The final lifecycle control retains actual legitimate owner completion and ordinary no-claim cleanup.

Raw unit stdout SHA256 `c8ba7bb29cfb319578a6978064d0576ce441a2394c5a2f733a43f80cc128b721`; lifecycle stdout SHA256 `dd1a78aad45b59b2b87c97cb36914a431f639268ca34c1e1aa3d70ba10708aaf`; exact source amendment SHA256 `55af51c1f44f2f9f2bf7bae4624e037916aef33962d5362ee26acb08a262b88f`. Durable archive SHA256 `6ee64ded89973f3a62644205f9aeb7800cab81645eb51210422538925be8ee60`, manifest SHA256 `40912c7fedbf9fa8c7e7e52603e07f3d87a03946f2f3f7f5a7a3e3720ba49a48`, 8/8 rehashed. Independent source review accepted the defensive invariant; final independent evidence review and exact-candidate gates remain required. No real ledger mutation, no authorization or platform PASS implied.
