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

## v14 continuation: F12 original destinations and recovery boundary

The fresh remote/local baseline f498b53961294eddde94f26d727dff16a6e017c9 matches the previous Draft handoff. The historical interrupted candidate was 67a8682, full T018, cargo test --offline --locked, host wrapper terminated without accepted receipt/log. Independent read-only review of recorded arguments confirms the canonical receipt path matches the first destination key. The exact explicit log argument for the second interrupted attempt was not present in the available records. The first full attempt's documented explicit log argument and the native default (resolved receipt plus .log) were tested as distinct hypotheses using the native status command, each RC2. Both match the receipt only; neither matches the second claim. The second destination identity remains UNKNOWN. A case-folded native match is not exact original spelling or process termination proof. Do not invent a destination or use these hypotheses to execute replacement verification.

The specific old-format blocker remains absent complete writer-cohort proof, plus unresolved second destination. New-generation custody and native publication ownership are an independent engineering path; the old claim bytes remain unchanged. A later new-generation test cannot retroactively prove legacy writers stopped. Existing managed publication should bind exact acquisition identity under existing coordination before artifact mutation, rollback or cleanup; external/child direct writes remain outside such a guard unless separately contained. No recovery decision or accepted receipt follows from this read-only investigation.

## v16 implementation boundary — Windows prelaunch generation

The supported new mechanism is explicitly opt-in, not a migration or retry of the original T018. Inline Parent verification must have a checked local fixed NTFS state volume, exact modern current-owner epoch and symbolic branch, contained distinct run-local receipt/log, and no execution reuse, worker attempt or structured/raw result channel. Unsupported inputs fail closed. A new generation records the worktree, native run identity, owner, branch, task, request fingerprint and exact canonical private destination identities with path hashes. This bounded record enables local status to reconstruct the original paths without guessing. Do not publish those local values.

Under existing repository-to-namespace coordination, the verifier establishes exclusive non-inheritable custody and durable PRELAUNCH phase before the active cohort marker and individual member reservations. The marker is visible to prior binaries as an unsupported active reservation, and current readers recognize the logical destination set even during partial member acquisition or recovery. Before any managed artifact mutation or external command admission, validate exact cohort/owner/branch and make the irreversible MAY_WRITE phase durable. Later managed mutation retains existing exact reservation checks and checks the armed generation. No post-admission process-tree terminal proof is inferred; interrupted MAY_WRITE generations remain blocked, even if a wrapper has stopped.

Explicit Parent preview/recover revalidates exact selected generation, owner, branch, original paths, reservations, protected state and current coordination; the custody object must be the exact previously created object and exclusively reopenable, with unchanged PRELAUNCH state. The durable recovery audit retains original common bytes and member-presence disposition before releasing members; the marker is the final admission barrier. Partial recovery resumes only the same generation, and completed replay never changes a successor. An interruption before creation of the active marker may leave private sidecars without an admitted writer or reservation; they are not proof of a completed transaction. No successful verification receipt or review is produced by recovery. Actual interrupted proof remains incomplete until a fresh exact verification succeeds.

This is deliberately not a general writer-containment or legacy migration mechanism. New prelaunch recovery does not establish arbitrary post-launch child/raw/external-output termination, crash consistency of every protected multi-file operation, or any authorization to recover the old T018 pair. F16 short-lock release and the independent native ledger gate remain distinct.
