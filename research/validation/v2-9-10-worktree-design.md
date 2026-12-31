# v2.9.10 Worktree Reuse baseline and independently reviewed design (T023)

## Immutable baseline
Historical baseline ff09a79840093a3c4363efee016c59634c0eacf9, Git tree 5610a665dfddf0111bd3583c8183c6f28686e9cf. Source design inspection and isolated proposal baseline 02fe4ed65a17b13018d3a18eae1fab6768577d74. These are historical read inputs, not a claim about later source. Existing run state and actual campaign checkout untouched by all fixtures.

Both installed released and prior candidate release-profile binaries report package 2.9.9. Four disposable real linked-worktree Git cohorts (Ship and Research Ship, each binary) use separately isolated state and equal HEAD branch A→B→A. Initial Research fixture lacked valid plan/index, retained as invalid historical attempt and corrected in separate fixture; no score inferred from invalid run. Authoritative raw Ship cohort evidence SHA256 87E1454FED6FAEF3B8880E546767DF3D1E39AACADA8EEF78B3BDE4999EB3550D; corrected Research cohort evidence SHA256 6D974EA415754BE68EB55AD5B9D931E5FD294722EA5A05A114D578B05510FC1F.

| Actual command sequence, each namespace and binary | Before result |
| --- | --- |
| guard new-run on A, then guard run-check --run-id A | RC0; well-formed initialized fixture |
| Git changes branch externally A→B at same SHA; run-check A | RC2 branch_mismatch, can_adopt=false |
| guard resolve-run --run-id A --set-current from B | RC0 (contradicts native read-only identity decision) |
| guard new-run B with current incomplete A idle | RC0, replaces pointer, not evidence of safe completion |
| wrong-branch A adoption after B initialization | RC0, actual B pointer replaced |
| Return A; run-check/list current/history | RC0; history both IDs retained |

All four fixture cache sentinels SHA256 9B10E5DE9A89C2986A1DFB846D75CC08FCCB7485A69CE3E8BF7CAD846336D87B before/after; Git clean. This reproduces concrete selection/adoption gaps; it does not identify every possible prior user diagnostic.

## Design (reviewed before campaign implementation)
Path-based worktree key remains the shared writer identity; no path+branch key that loses prior reservations. Native lifecycle actions: read-only status, expected-run/epoch/head/branch release, guarded atomic reuse or explicit safe recovery of pristine uninitialized allocation. Existing state and historical runs readable; newer lifecycle-managed writers require exact authority. No Git branch changes or cache cleanup by B3. Legacy known-branch mutation must not carry old ownership to another branch; preserve genuine independent worker behavior and existing stale receipt negative with valid separate producing run.

- Status shows both namespaces, actual/saved branch and head, current id/token, disposition, history candidates and specific blockers. No write on query. Explicit resume requires saved/live branch/ancestry/identity, matched run ID if ambiguous, no stale/other writer evidence.
- Release is deliberate and exact-token bound, preserves real status/reason/history and all prior proof, no artificial PASS. Clean, symbolic branch, exact worktree and repo, stopped/terminal actual workers/verification, no reservations. Non-PASS release requires explicit reason and real reconciliation, mere age/absence/merge insufficient. Prepared release is not complete authority; block owner publication/adoption and resume while prepared, only explicit supported recovery or completion. Idempotent replay must not mutate a newer epoch.
- Reuse validates previous current and both namespace ownership inside native repository→namespace locks, allocates durable strict identity before pointer publication, publishes new run pointer atomically, no intermediate independent release/new-run gap. Live branch/head/dirty/mid-operation and exact pointer revalidated; failure preserves prior current or recoverable prepared state. Ignored cache remains on disk, never copy task statuses/charges/receipts/approval/run authority.
- Crash before checkpoint: allocation anchor contains exact namespace/repo/worktree/run/branch/head/epoch; recovery only for pristine exact matched state with no artifact/claim/dispatch/unknown content or competing pointer. No fabricated progress; initialize real checkpoint only after supported publication. Interrupted/corrupt allocation and historical release records fail closed; full strict managed pointer and historical epoch lineage checked for authority, not merely pointer existence.
- All direct owner-only manifest/context-cache/ledger/verify and dispatch publications participate in actual shared lifecycle admission/ownership protections; keep existing repo→namespace lock order, preserve worker claim and legitimate terminal verification publication. Older binaries do not enforce managed semantics; same compatible binary and state root required, no manual state writes, no installed replacement now.
- Both Ship and Research Ship route explicit task intent/clean idle completed predecessor into guarded lifecycle, same-branch valid unfinished resume, explicit new independent task cannot silently overwrite unfinished; bare status read-only. Wrong-branch resume advises correct branch without changing pointer. Keep pure-FS hook advisory.

Independent design review ACCEPT for these requirements, not scratch source or release acceptance. Reviewer specifically found allocation crash window, strict generation/history authority, legacy/cross-namespace direct writes, initialized PREPARED-state and historical record validation hazards; those are mandatory implementation/regression obligations, not waived. T024 must independently resolve source findings and run actual controls; T025/T018 current final proofs remain required.

