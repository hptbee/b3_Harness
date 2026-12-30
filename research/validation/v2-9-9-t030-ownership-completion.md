# v2.9.9 expanded verification ownership and receipt binding (F08–F09)

## Scope and authority

Owner-approved Local PC remediation; historical baseline `7c3ce51b0c11dd3254419c7e9407e6a407f0e70a`, main `97b3ad1afb6527fdb4062861bf77936067d4a997`. Scoped source candidate `7d37acb4ca8a60a71ca2b427e2c19d795ed39a47`, tree `1710a0d92ebc22271941d1d94d92f57090492267`. Tests executed using actual Windows Rust 1.100.0, locked/offline, at most three Cargo build jobs and two test threads, private disposable fixture state. No external fixture endpoint, real ledger mutation, capacity change or production dependency.

## F08 — confirmed local ownership defect

A run-level active verification claim previously identified the execution/destination but did not persist the actual execution worktree. Lifecycle admission inferred ownership from the current pointer or historical progress root. This can be incorrect for a legitimate non-current run executing from a different linked worktree.

The native barrier witness `v299_f08_linked_worktree_verification_reserves_actual_root` exercised a disposable linked worktree and harmless local verification. Baseline source with the identical new integration test: **RED** RC101, 0/1, 2.97 s test execution, 35,391 ms total; the actual held execution worktree was wrongly admitted. Corrected source: **GREEN**; execution-overlap admission is refused, an independent historical worktree remains eligible, and the actual verification owner reaches terminal publication. Existing claim retention and adoption controls remain intact.

The fix records the verified execution root in new native v2 active and destination claim tokens. A shared bounded parser validates new owner paths and legacy claim tokens. Sibling lifecycle and dispatch admission inspect actual claim roots under the existing repository/namespace locks instead of inferring the verifier's worktree. Same-run isolated-writer admission also checks those reservations. Cross-run read-only admission remains unchanged. Legacy v1 claims lacking proof of actual root, malformed claims, and unsafe paths remain fail-closed; neither time nor PID heuristics clear reservations. Existing terminal publication and destination attempt-succession code is retained. Distinct roots remain eligible where proven. A retained active/unknown same-root verification reservation can continue to block isolated writer replacement until legitimate owner completion or explicit native recovery; a dispatch exit alone does not prove the verifier process has ceased.

Coverage is scoped: actual linked non-current verification and cross-namespace new-run admission, independent root and terminal publication, direct native admission unit (overlap/nested/malformed/legacy), existing dispatch-first control, destination ownership/successor and read-only/mutation parity, and existing retention/resume/prune integration controls. No claim that this targeted proof replaces cumulative full or independent review.

## F09 — historical technical proof versus task-bound proof

Existing verifiers support unregistered standalone technical evidence and omit a task binding when no task is supplied; that historical Linux receipt is technically valid if its native check passes, not evidence of completed T027 attempt. Registered task-owned destinations already reject missing task ID. No production change, historical mutation, reconstructed receipt or implied task completion is needed.

The native fixture `v299_f09_task_bound_final_verification_receipt` registers a separate actual technical validation task, creates a real dispatch, invokes full verification with the emitted attempt, validates the exact commit/command/scope/attempt and records a host-confirmed completion only when the command has actually terminated. It verifies the task, run, attempt, HEAD and retained log-owner identity. Brief output can validly omit log owner when no raw log is retained; the witness emits a real retained output log rather than asserting ownership of nonexistent bytes.

For an actual independent technical validation run, use supported operations only, substituting actual returned values and the actual intended offline command:

1. `guard new-run --repo-root <candidate> --namespace ship --slug <technical-validation>`, then `guard resolve-run --repo-root <candidate> --namespace ship --run-id <returned-id>`. Use private state and retain the authentic native run schema.
2. Write the actual technical task plan in the native run's `master-plan.md`. A bounded independent T027 technical task uses plan version 1, actual read inputs, declarative task scope, a real outcome/verification command, and no synthetic completed campaign prerequisites. This does not change the cumulative plan's task identities or its formal ledger.
3. `guard plan-check --repo-root <candidate> --plan-path <run>/master-plan.md`; record the actual `task|T027|fp=...` output.
4. `guard run-dispatch --repo-root <candidate> --namespace ship --run-id <run-id> --action record --task-id T027 --agent-id <actual-verifier-identity> --plan-version 1 --fingerprint <actual-fp> --mode SHARED_READ_ONLY --worker-root <candidate> --read-paths <actual-read-inputs>`. Record the returned attempt identity; do not declare invented writes or a nonexistent worker.
5. `guard verify-run --repo-root <candidate> --task-id T027 --attempt-id <actual-attempt> --scope full --verify-cmd <actual-offline-command> --receipt-path <run>/evidence/T027.verify` (full scope implies all paths). Preserve actual receipt and raw log.
6. `guard verify-check --repo-root <candidate> --receipt-path <receipt> --expected-scope full --expected-cmd <actual-offline-command> --target-commit-sha <exact-head> --attempt-id <actual-attempt>`. Check a successful receipt's full task, run, attempt, source, plan, contract and command identities.
7. Only once the actual command and worker have terminated, record the actual host-confirmed dispatch exit with `guard run-dispatch --action exit`, the same run/task/agent/attempt and actual outcome. Preserve the linked run schema, plan, genuine native dispatch records, receipt and log together. Do not claim this separate technical execution proves the historical formal ledger.

## Exact targeted evidence

All three final corrected-source commands RC0, no skipped/ignored/measured selected tests. Separate warm focused executions:

| Command (`cargo +1.100.0`) | Selected outcome | Child suite time | Wall time |
| --- | --- | ---: | ---: |
| `test --offline --locked --test run_intelligence v299_f0 -- --test-threads=2` | 2/2 PASS | 2.76 s | 2,858 ms |
| `test --offline --locked --test run_intelligence v299_t009_active_claim -- --test-threads=2` | 2/2 PASS | 8.96 s | 9,039 ms |
| `test --offline --locked --lib v299_f -- --test-threads=2` | 5/5 PASS | 0.37 s | 3,195 ms |

RED exact selector: `test --offline --locked --test run_intelligence v299_f08_linked_worktree_verification_reserves_actual_root -- --exact --test-threads=2`. Baseline production source unchanged; copied test source only into isolated RED worktree; RC101 intentional witness.

Raw artifacts SHA-256 (stdout; stderr):

- RED: `f09c38623862a30f3bd4485cb4fbcb7447cc27d1f2df6ba6e126d7b7cba3e832`; `b90173248d9f52352e31d4f6a7ec91ceb307913190b469008a4ce739fa6dab3e`.
- Corrected native: `ec7dfcc6b5ba240070f85c8aed4e257e25b30dd75a2dced8c17572b3f6e7e27f`; `51f2eec274e0086ded4b6bc91a53bc9c2c82a84d522a7441f4aaca0ad367e97a`.
- Sibling retention: `40f6892e1cf789c687b6c01f874e1811b9a40b28a58528f2cf55980fc2edc54e`; `51f2eec274e0086ded4b6bc91a53bc9c2c82a84d522a7441f4aaca0ad367e97a`.
- Library: `189452ed90792e995116e2057831b86546214f8919f1c9cdbb006eec123e5c14`; `e6aa67465a681b57d56252d946de85c297fd8ca5816e7f645711c46c2cd545ef`.

Historical non-proof attempts retained as such: initial local compile lacked MSVC linker environment (fixed by using installed BuildTools); initial F09 witness used short output and mistakenly asserted a log owner despite no retained log; one log-capture helper printed cargo help rather than executing tests (corrected, excluded from counts). None certify a candidate.

Final cumulative independent review, full validation and formal ledger acceptance remain separate gates.
