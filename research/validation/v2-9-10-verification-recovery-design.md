# F10 verification-claim recovery: design and observed baseline

Status: partial investigation; recovery and T018 remain blocked until independently verified writer quiescence or authoritative fencing. No recovery transition has been executed.

## Baseline

- Exact reviewed candidate 27c61023983e81c256df3c45879347c332d8144f, tree da62b04f2c202f8cc60b2c2041e4d99b511a9f6f; existing Ship run and Draft PR #192.
- Native worktree status: current owner, clean, not idle. Run-check returned RUN_ATTENTION, sixteen valid prior tasks, T018 pending, verification coordination RUNNING_OR_ABANDONED; review ledger remains stale, 6/47 charges.
- Two preserved bare destination claims matched the historical digests. Native admission previously returned VERIFY_RUNNING RC2 before executing the child. The interrupted wrapper returned terminal; no completed current receipt.
- A read-only Windows process snapshot did not identify the recorded owner or direct children, or matching verification processes. Process absence is not proof of complete descendant termination. WSL reports no installed distribution; Linux native NOT_VERIFIED.

## Independent source review

Two independent read-only reviewers found that legacy v1/v2 claim tokens describe timestamp/owner-like suffix and optional worktree root; the opaque destination identity does not durably bind the complete process cohort, original command and destinations. The owning process removes its own exact token on ordinary Drop. An abrupt wrapper stop can leave a reservation that native admission correctly treats as active or abandoned. No current routine can establish safe recovery for arbitrary legacy inline claims.

Timed Windows verification uses job containment after child creation, with a possible interruption before containment is established; untimed execution and supervisor interruption do not provide equivalent durable proof. Unix also depends on the supervisor surviving to clean up the child group. A historical terminal wrapper and later process list cannot exclude detached writers. This is a missing evidence boundary, not proof that a writer is live.

## Acceptance boundary

Read-only status may report exact validated claim identity, kind, ownership where known and ambiguity. Mutation requires independently established termination of every potential writer or enforceable fencing covering prior writers, exact snapshot revalidation under native authority, durable evidence preservation and interruption/concurrency safety. A caller assertion, PID/age, missing process, or matching digest alone cannot satisfy this. Implement and test only supported semantics; no arbitrary deletion, new receipt destination, alternate run, or historical acceptance. Keep the existing cap and charges. Future controlled recovery requires actual positive and negative process/transaction controls; no PASS is claimed by this design.

## Remaining

Disposable full interruption and restart reproduction, native recovery implementation and positive recovery controls remain unverified. Current two legacy claims stay unchanged until positive evidence is established. No new PR, merge, tag, release or hosted Actions.

Master Plan v13 plan-check against archived native v12: PLAN_OK, 21 active tasks, five task-local invalidations (T018 and T027-T030); the sixteen prior fingerprints are unchanged by plan semantics. Actual active run-check after plan synchronization still reports approach version and watched-path freshness gaps; T027 is eligible, prior v12 evidence is retained as historical until independently reconciled. No formal current task acceptance is asserted.

Bounded host evidence follow-up: Windows reports the same boot preceding claim creation; no process creation/termination audit events were available across the inspected interruption interval. The observed process list did not identify the old owner or direct child. Full original process-cohort termination is still unproven. Do not infer from elapsed time or request a generic force operation.
