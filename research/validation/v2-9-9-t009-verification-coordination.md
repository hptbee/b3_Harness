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
