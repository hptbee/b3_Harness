# v2.8 Intelligent Orchestration validation

Baseline `0e686d1` is main with v2.5.1 and v2.6. From the existing contract, `plan-check` computes dependency readiness and critical-path priority, `run-check` rejects stale proofs and distinguishes verification from output availability, `check-wave` checks ownership and isolation inputs, and `run-dispatch` stores immutable reservations. These already support immediate downstream release, partial failures, selective replanning and early single-writer integration. Independent review and Bugbot remain governed by the existing review contracts.

## Changes and observed differences

| Scenario | Baseline | v2.8 evidence |
| --- | --- | --- |
| Initial dispatch without active workers | Partition output supplied wave rows. Only continuous mode supplied explicit admission and deferral. | The same guard call supplies `admitted_tasks` and `deferred_tasks`. Future rows remain a preview. Counts distinguish an empty queue from a legal task ID of `none`. In the three-task test at cap two, two tasks are admitted and one is deferred. |
| Configured sequential mode with a numeric cap | An explicit numeric cap bypassed serial mode at wave admission. | Serial mode still admits one. Numeric flags can lower the effective cap; previews and reservations use the same configured ceiling. |
| A plan was admitted before capacity decreased | A second disjoint worker could record a reservation even after capacity had dropped to one. | The same reservation call rejects the second record. An unconfirmed failure retains the slot; a confirmed exit makes the slot available. |
| Shared mutable fixture with disjoint source edits | Path conflicts were already supported when the fixture was declared. | The regression replays A and C admitted while B waits for A's fixture, then admits B while C remains active. External DBs and ports require host-side coordination. |
| Static dispatch guidance | 9,194 LF bytes in the dispatch reference; Ship core 9,433 bytes. | 9,116 LF bytes in the dispatch reference; Ship core 9,509 bytes. Always-on context stays at 13,658 bytes. |

The trivial path still needs no wave check or dispatch record. The changed paths add no command, configuration field, daemon, or state format. The reserve-time check counts existing active records within the same run, using the existing lock. Initial admission avoids interpreting hypothetical future batches. Independent work can progress during unrelated execution; native blocked-state, ownership, review and evidence requirements still apply.

## Acceptance coverage

| Cases | Evidence |
| --- | --- |
| 1–3 | `inline-simple-task.yaml`, `concurrent-independent-tasks.yaml`, `single_independent_chains_diamonds_and_fan_graphs`, the configured serial/admission regression, and the literal task ID acceptance regression. |
| 4–5 | `s32_continuous_dispatch_unlocks_bcd_while_e_active_and_caps_slots` and `s13_unintegrated_isolated_worker_output_then_merged`. These distinguish available dependency outputs from isolated verification. |
| 6–8 | Existing cross-wave read/write and write/write conflict tests, `wave_serializes_writers_that_share_a_mutable_fixture`, and the duplicate-active/partial-failure regression. |
| 9–10 | `s04_unaffected_active_worker_across_replanning`, `s05_late_stale_worker_result_rejected`, and `f10_f11_dependency_invalidation_and_immutable_dispatch_identity`. |
| 11–13 | `dispatch_record_rechecks_capacity_after_configuration_changes`, slot saturation, `host-limitation-sequential-fallback.yaml`, and missing host status, unconfirmed exit and resume tests. |
| 14–15 | `independent-reviewers-preserved.yaml`, native review ledger acceptance, stale evidence cases and `validation_failures_stages_and_verified_output_availability`. |

The YAML fixtures document host policy. Native tests exercise the guard outcomes, including denial when the evidence or slot is unavailable. Live Cursor orchestration and native Cursor Bugbot are unverified. In this Codex run two independent read-only audit workers were dispatched concurrently against one worktree and returned initial findings. Their turns did not complete because the host reported a credit limit. That observation confirms the dispatches and interim handoffs only.

No matched end-to-end before/after host run was captured. Dispatch and handoff totals, waiting time, verification duplication, worktree creation across representative full runs, and runtime context/token cost are **UNKNOWN**. This implementation does not add worktrees or verification commands to the workflow fast path.

## Integration

The combined branch includes v2.7 from main at `f0a9548`. Both sets of run-intelligence regressions are retained, and context packet, cache and resume formats are unchanged.

Recovery admission now rejects unresolved progress and active-table ownership under the dispatch lock. Mirrored active records count once. Record a new worker before marking it active. A matching confirmed exit releases ownership. Refresh the progress projection before using run-check to recompute the wave. Conflict-only initial partitions retain exit 2 and offer one candidate for a fresh singleton check. Tests cover both serial configuration and an explicit one-slot cap.
