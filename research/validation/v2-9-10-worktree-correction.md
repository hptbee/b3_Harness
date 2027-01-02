# v2.9.10 — T026 managed worktree correction

## Disposition

An independent cumulative architecture review of integrated T024 commit
`b2e064e4791c92b5f08ca3c8d10ed8c8c92a1222` identified a HIGH ownership-consistency
regression. The lifecycle inspection accepted a managed initialized pointer
with a missing generation or explicit worktree root as a legacy-shaped
pointer. It could advertise a newly derived token and admit a release/reuse
that ordinary managed ownership operations would reject.

A disposable regression reproduced the generation-loss case: the exact
selector failed (0/1, runner RC101, 4.93 s); status returned RC0/idle and release
returned RC0/WORKTREE_RELEASED. The correction centralizes the managed-pointer
root and generation invariant in the existing lifecycle inspection; legacy
valid pointers continue using existing compatibility rules.

The isolated post-fix suite selected four tests, all passed (RC0, 42.18 s).
The amended regression exercises missing generation and missing explicit root,
both namespaces, exact damaged tokens, denied status/release/reuse/adopt/manifest
operations and unchanged prior state/history. Existing lifecycle, interruption,
legacy and concurrency controls remain selected. Independent static patch
review ACCEPT, patch SHA-256
`CA6F77AB7A899085CE89CC44C1C53E2288E07BD4404F0EDAB15E8D74C3E3F7CD`.

## Canonical frontdoors

The existing Ship and Research-Ship canonical commands and their adapter skills
must route through actual lifecycle status before any mutation, block PREPARED
states, and verify explicit adoption. The native script command table includes
worktree-lifecycle. The compact patch and static regression controls retain
the existing 14 commands, existing task/namespace semantics and command/adapter
parity. Frontdoor patch SHA-256
`C9C229AB07D7AE717169C386237D073D4F59AED74B81F888D24D38170C49EB0F`.

The isolated RED/GREEN is not the final-candidate receipt. T026 requires current
integrated native lifecycle testing, static contracts and strict context; T024
must subsequently revalidate its complete original obligations, followed by T025
and exact committed T018. No ledger, historical charge, ownership state, release
policy or version was changed to obtain acceptance.

## Legacy transition compatibility — independent follow-up

Fresh security review of first integrated correction 6164232 identified a
real legacy compatibility regression: after first release creates a lifecycle
origin, revalidation rejects a genuine generation-less pointer. The released
v2.9.9 pointer format contains a run identifier and explicit root but no
generation. Disposable RED reproduced release RC2 after origin creation
(0/1, 1.77 s), without modifying actual campaign state.

The final narrow correction binds the exact genuine old token to a pending
legacy origin, validates expected history/root, reports PREPARED during
interruption, and seals that origin before publication of a modern epoch.
It preserves denial of missing managed metadata and subsequent old-token
replay. The independently reviewed production patch passed the five affected
lifecycle selectors (5/5, 45.12 s). A final expanded exact selector (1/1,
17.69 s) covers eight actual scenarios spanning run-ID-only and the actual
v2.9.9 root-bearing formats, normal release/reuse, both interruption stages,
idempotence and historical pointer replay denial after re-adoption.

Independent security and architecture ACCEPT the production patch; final
both-format test expansion independently verified production-identical and
no weakened assertions. Final patch SHA-256
BD2AD93DC8FFD0F12EE35A6C3C68FF8A0060C45F9B528F3FC7460AA648AECCE9.
Earlier T026 receipt and static 38/38 remain historical; next integrated
native lifecycle receipt verifies this exact scoped source, and T024/T025/T018
retain their own current mandatory obligations.
