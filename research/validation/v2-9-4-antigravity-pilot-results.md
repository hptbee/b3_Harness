# v2.9.4 Antigravity live implementation pilot

**Date:** 2026-12-24  
**Status:** Descriptive pilot; full lifecycle and controlled efficiency comparison **INCOMPLETE / UNKNOWN**.

## Observed result

Six live implementation attempts (three tasks, two arms, one repetition per task/arm) were captured and independently hidden-graded. Native Antigravity passed **2/3** tasks; Antigravity with B3 v2.9.4 passed **3/3** at the pre-review implementation boundary. All six candidates passed their public tests. The distinguishing case was P05: Native missed an explicit request-cancellation requirement while the B3 candidate passed every hidden check.

These are counts from this pilot, not a general pass-rate improvement or causal estimate. The B3 candidates stopped before independent review, and two Native pre-review snapshots were unavailable. The full Ship lifecycle, model-matched efficiency, token savings, and cost savings have not been demonstrated.

## Environment and identity

| Field | Recorded value |
| --- | --- |
| Frozen release | [v2.9.4](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.4) |
| Source SHA | `a6447eb2f6c89ccb8bc0cdb3ee05df426d6ba64a` |
| Pilot binary | `b3 2.9.4`; SHA-256 `3224306632727F6C1F955AD4E670CBB88293608CED87373FC05B989A048F5C8E` |
| Host / platform | Antigravity App 2.43.1 / native Windows |
| Parent model selected in UI | Gemini Helium (High); actual subagent model and effort `UNKNOWN` |
| Arms | NATIVE (no intended B3 activation) vs B3 (`/b3-ship --inherit`) |
| B3 settings | `routing = "native"`, `auto_escalate = false`, maximum escalations 0, Bugbot off |
| Static always-on context | B3: 13,567 B, zero strict-budget warnings; not runtime tokens |
| Corpus | P01, P05, P08 from the [paired-pilot specifications](../../tests/fixtures/v292/paired-pilot/README.md), materialized as isolated starter repositories |

The historical v2.9.2 experiment arms are not the arms used here. Observation boundaries follow the [evaluation protocol](../../docs/evaluation.md#v291-observation-boundary-quality-protocol-a--b--c).

## Six-run outcome

PASS/FAIL in the test columns denotes product-test outcomes on the captured candidate, not a full workflow PASS.

| Run | Task / size / risk | Arm | Captured tree (prefix) | Public tests | Hidden grader | Lifecycle / observation |
| --- | --- | --- | --- | --- | --- | --- |
| R01 | P01 / XS / LOW | NATIVE | `7bd38e97` | PASS | PASS | Reported complete; A = B |
| R02 | P01 / XS / LOW | B3 | `7bd38e97` | PASS | PASS | A only; INCOMPLETE |
| R03 | P05 / M / HIGH | B3 | `ee640cbe` | PASS | PASS (5/5) | A only; INCOMPLETE |
| R04 | P05 / M / HIGH | NATIVE | `b799b4c5` | PASS | FAIL (4/5) | Reported complete; A unknown |
| R05 | P08 / M / HIGH | NATIVE | `2812a776` | PASS | PASS | Reported complete; A unknown |
| R06 | P08 / M / HIGH | B3 | `88d57632` | PASS | PASS | A only; INCOMPLETE |

The pilot reported identical clean starting commits within each pair:

| Task | Starting commit |
| --- | --- |
| P01 | `1da1b777db9bbe57da36ac9633106c4cc4e8378f` |
| P05 | `ab8db84d5f52cad56b942f27ee563c9518ecec42` |
| P08 | `4cfc5990eb32eb8367c5b6de999384fe5dcd0ba8` |

These are identifiers from the local experiment, not links to publicly available Git objects.

## Paired observations

- **P01 — timeout label:** Both arms produced exactly the same one-line fix and tree. The B3 receipt reported 261 ms verification time; this is not total task latency. Small-task overhead remains unknown.
- **P05 — async UI selection race:** Native passed the public tests but omitted cancellation of superseded requests. The B3 candidate covered cancellation and stale-response handling, including re-entrancy, and added focused regression tests (125 added test lines). This is an observed requirement-coverage difference on one task, before independent B3 review.
- **P08 — SQLite transaction and retry:** Both arms passed all hidden checks. B3 also added nested savepoint handling; the pilot does not establish whether that extra behavior was necessary. More code is not automatically better.

## Observed timing (not controlled wall-clock)

The updated operator report extracted the following local timestamps (2026-12-24, UTC+7) from files, snapshots and verification receipts. Native chat-start times were not recorded, sessions partially overlapped, and every B3 run paused before independent review. End-to-end duration and comparative speedup therefore remain UNKNOWN.

### B3: observed pre-review spans

The observed span runs from the recorded `new-run` timestamp to the later of the recorded verification receipt timestamp and the last `progress.md` write. It excludes any activity before `new-run` and the remaining review, remediation and finalization phases; it is not full chat duration.

| Run / task | New run | Source edit | Verify receipt timestamp | Progress last write | Observed span | Receipt duration |
| --- | --- | --- | --- | --- | ---: | ---: |
| R02 / P01 | 19:08:23 | 19:09:08 | 19:10:07 | 19:10:15 | ~112 s (1m 52s) | 261 ms |
| R03 / P05 | 19:08:13 | 19:10:05 | 19:11:16 | 19:11:13 | ~183 s (3m 03s) | 260 ms |
| R06 / P08 | 19:09:17 | 19:10:12 | 19:10:52 | 19:10:44 | ~95 s (1m 35s) | 263 ms |

- Mean observed pre-review span: **130 s (2m 10s)**; sum of per-run spans: 390 s, not batch elapsed time.
- Mean recorded verification duration: **261.3 ms** (range 260–263 ms). These are receipt-reported verification durations, not an isolated Rust-core microbenchmark or total agent runtime.
- Overlapping B3 batch envelope: **183 s (3m 03s)**, from 19:08:13 to 19:11:16. This is an inter-session timestamp envelope, not a demonstration of internal parallel orchestration speedup.
- P01 had a source edit at +45 s and another ~67 s elapsed before the last recorded event. This is an overhead investigation signal, not an isolated measurement of planning or verification overhead.

### Native: observed edit and snapshot timestamps

| Run / task | Chat start | Source edit | Snapshot A | Snapshot B | Edit to B |
| --- | --- | --- | --- | --- | ---: |
| R01 / P01 | UNKNOWN | 19:01:02 | 19:02:19 | 19:03:59 | 177 s |
| R04 / P05 | UNKNOWN | 19:01:50 | UNKNOWN | 19:03:21 | 91 s |
| R05 / P08 | UNKNOWN | 19:02:20 | UNKNOWN | 19:03:22 | 62 s |

Native mode was restarted before the tasks and a mis-pasted prompt was recorded. Neither the restart nor that prompt establishes a valid per-run start timestamp. Edit-to-snapshot elapsed intervals can include operator delays and other activity; they cannot be compared to the B3 pre-review spans as equivalent task durations.

### Timing interpretation

All three B3 candidates passed the hidden grader within the observed pre-review captures. The timing data describes this pilot only: no controlled Native-versus-B3 latency ratio, small-task overhead percentage, throughput gain, or time per verified completed lifecycle is established. Future trials should record prompt submission and matched A/B/finalization timestamps, active execution time versus operator waits, and overlap separately.

## Evidence and limitations

The supplied operator report records 12/12 hidden-grader controls passing (9 known-bad rejected and 3 known-good accepted), clean matched starting trees, and snapshot captures preserving the original index and working-tree status. All three B3 candidates had verification receipts, but all paused at `SNAPSHOT_A_READY` before independent review and commit. Receipt presence is not proof of full Ship completion.

| Dimension | Status / evidence boundary |
| --- | --- |
| Frozen runtime and starter trees | Reported verified |
| Native / worker isolation | PARTIAL: plugin and skill registrations were paused and file-tool deny rules worked, but terminal non-workspace access remained ASK. No leakage was reported; it cannot be ruled out. |
| B3 runtime | Reported verified; three runs shared a state root with separate repo-hash directories, rather than separate per-run roots |
| Model and effort matching | UNKNOWN for actual subagents; UI selection and requested inheritance do not prove execution identity |
| Snapshot boundaries | Native A missing for P05/P08; all B3 captures labeled B actually contain A (pre-review) |
| Review/remediation | B3 0/3 completed; Native review/remediation completion UNKNOWN |
| Product-test discrepancy | Native 1/3 public-green/hidden-red; B3 0/3 on captured pre-review candidates |
| Full-lifecycle false PASS | UNKNOWN; no completed B3 Ship lifecycle to assess |
| Runtime tokens, cost, quota delta | UNKNOWN |
| Observed B3 pre-review timing | 95–183 s; mean 130 s (timestamp-derived, overlapping runs) |
| Full task latency / comparative speedup / small-task overhead | UNKNOWN; Native start times unavailable, unmatched observation boundaries and incomplete B3 lifecycle |
| Cost per verified result | UNKNOWN; incomplete lifecycle and billing evidence |
| Environment restoration | Required by the operator report; not confirmed by this evidence |

## Interpretation and next steps

This pilot is a useful descriptive quality signal, not a completed controlled comparison. With only one repetition per task, different observed lifecycle stages, partial filesystem isolation and unverified subagent routing, it does not establish causation, generalized improvement percentages, review effectiveness, runtime efficiency, or cross-host readiness.

For subsequent trials, verify hard worker filesystem isolation and independent state roots, capture matched A and B boundaries, preserve mandatory review through finalization, use complete operator-approved budgets, and repeat matched pairs. Keep these small fixtures as smoke checks; use representative multi-module product tasks for larger planning, parallelism, integration and recovery comparisons. Use a telemetry-capable host when measuring actual lifecycle tokens or billed cost. No benchmark infrastructure or release-policy change is implied.

**Provenance:** Sanitized summary of the supplied local `v2_9_4_antigravity_pilot_results.md` report (2026-12-24), including its updated observed timing section. Timing arithmetic was derived from the supplied timestamps; raw timestamp sources were not independently inspected. The experiment, raw records, candidate trees and hidden suites were not independently rerun or inspected for this documentation update. Local paths, personal configuration, raw transcripts and hidden grader contents are intentionally not published. The [validation index](README.md) preserves this point-in-time result separately from deterministic regression fixtures.
