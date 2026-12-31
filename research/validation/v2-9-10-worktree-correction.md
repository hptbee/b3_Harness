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
