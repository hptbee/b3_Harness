# v2.9.10 Wave 1 — Workflow overhead and verification reuse

**Boundary:** released B3 2.9.9 on Windows, read-only audit of unchanged source at `e8ed2e3`; disposable deterministic checks, not live model trials.

## Audit and applicability

[Ship](../../workflows/ship.md) permits exact inventory/diff reuse, current receipt reuse and skipping the immediate verify-check after successful unchanged verify-run; resume/drift, required full scope, ownership, integration and mandatory fresh reviewers still apply. [Static analysis](../../workflows/references/static-analysis.md) requires exact cmd/scope/paths/cases and explicit config dependencies; no duplicate lint when current evidence suffices. [Verification source](../../src/guard/verify.rs) lines 533–554, 6080–6150, 8700–8784: PASS/RC0, matching command/environment hash, scope/path/case/log proof and native freshness before reuse. Lines 7312, 7390–7392, 8091–8158: running owner RC2 is not PASS. [Convergence](../../review-loop/convergence.md) preserves separate review/Bugbot identity and required final review. Audit found no confirmed production defect in this bounded scope.

## Paired deterministic replay

Five independent synthetic Git seeds with `src/a.ts`, `src/shared.ts`, and `package.json`. Equal command asserts both source/dependency values are ok; increments an external execution counter. Both arms: two native verify-run calls over the same exact relevant paths, scoped source and command. A = fresh/fresh. B = fresh/explicit matching receipt reuse. Frozen same-input comparison, order AB/BA/AB/BA/AB. Each uses a different receipt destination; state isolated. Actual command count = two CLI calls in each arm. Subprocess execution counts below are distinct. Wall is measured Stopwatch around calls (not summed parallel intervals); native command duration fresh ~185–201ms, reused 0ms. No queue/model/review time exposed; not a live model comparison.

| Repetition | A elapsed ms | B elapsed ms | A actual checks | B actual checks |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 996.56 | 723.61 | 2 | 1 |
| 2 | 951.33 | 743.05 | 2 | 1 |
| 3 | 990.19 | 701.10 | 2 | 1 |
| 4 | 932.29 | 763.23 | 2 | 1 |
| 5 | 979.57 | 702.62 | 2 | 1 |
| Mean | 969.99 | 726.72 | 2 | 1 |
| Median | 979.57 | 723.61 | 2 | 1 |
| Range | 932.29–996.56 | 701.10–763.23 | | |

20/20 native calls RC0. Ten checks executed in A, five executed plus five legitimate reused receipts in B. All matched seeds successful, so time per successful two-obligation outcome equals mean above. Mean measured wall reduction 25.08%, not 50% runtime improvement; 50% fewer subprocess executions. No claim of code quality, live latency, tokens, costs or defect reduction.

Native route: `b3 guard new-run --namespace ship --slug overhead-N` / resolve-run on synthetic repo, then `b3 guard verify-run --verify-cmd <exact-frozen-command> --receipt-path <receipt> --task-id T001 --scope scoped --relevant-paths src/a.ts,src/shared.ts,package.json [--reuse-from <source-receipt>]`. The check command uses PowerShell Get-Content and verifies both values; Add-Content external counter records each actual execution. Exact raw arguments and receipt hashes retained privately.

| Control | Observed | Interpretation |
| --- | --- | --- |
| changed command with identical result | RC0, fresh, one execution | command mismatch invalidates reuse |
| narrowed receipt checked as full | RC1 scope mismatch | cannot prove full |
| full scope from scoped | RC0 fresh, one execution | actual fresh check |
| full to compatible scoped | RC0 reused, zero executions | legitimate alternative |
| changed shared dependency (bad) | RC1 FAIL, one execution | no hidden failing case |
| changed source (bad) | RC1 FAIL, one execution | no hidden failing case |
| failed receipt as source, restored valid data | RC0 fresh, one execution | failure not reused |
| missing source receipt | RC0 fresh, one execution | absence not reused |

Initial scope attempt incorrectly passed literal ALL to verify-run full and returned RC1 with no execution; preserved. Corrected per existing tests by omitting relevant-paths for full, and used expected-scope full on verify-check. No production fix. Separate direct environment-change, corrupt-receipt and concurrency tests inspected but not rerun; live review remediation outcomes unavailable. Controls are synthetic; no comparison of full production suites or quality scores.

Raw private result hashes SHA-256: `a869e41b7cb085d7bcd75da2cfed84dc1872904c1e2af4a52265bad486469f72` and corrected scope `ad8be67f615df8ba2f03b7a96d1f76b1a671e0f2e9c6e87adb050abb9c9fa2ba`.

## Recommendations

- **KEEP/APPLY NOW:** reuse exact inventory and skip immediate duplicate verify-check when unchanged; compact handoffs, one run lifecycle, independent safe partitions. Parent used T001 verify-run as receipt and precommit validated it; no separate immediate verify-check. Current source inventory was reused for plan pre-init decision. Required precommit and run-check are separate obligations, not avoidable duplicates.
- **INVESTIGATE:** measure host-stage waiting/dispatch and redundant context planning using paired real tasks with equal checks and review. The historical #191 242/472 commands and 610.42/852.65s means are scheduling/coordination-confounded and not a causal baseline.
- **KEEP:** fail-closed stale/fail/ownership controls, required cross-boundary checks, exact independent cumulative review. No production changes.

Native scoped report receipt under Master Plan v3 checked whitespace in the scoped staged Markdown diff; that command alone cannot prove that a change was staged or that the expected path changed. The separate native precommit guard checked staged scope and receipt binding at delivery. Substantive evidence and independent review above remain separate obligations. No prior fixture result is reclassified as a fresh production check.

## Wave 6 corrections - F02, F03 and F04

F02: Detailed historical instrumentation is descriptive, not causal. Independent source/evidence audit of merged [#189](https://github.com/hptbee/b3_Harness/pull/189), [#190](https://github.com/hptbee/b3_Harness/pull/190), [#191](https://github.com/hptbee/b3_Harness/pull/191) and the initial #192 Ship run delivered these observed figures:

| Observation | Native | B3 | Classification |
| --- | ---: | ---: | --- |
| #189 prefreeze commands | 1,568 | 2,717 | mixed; +73.28% B3, individual repeated commands require freshness adjudication |
| #189 repeated identical argv | 7 | 126 | candidate duplication, not proof of avoidability |
| #189 test commands | 375 | 571 | required/revalidation/reuse mix UNKNOWN |
| #189 measured wrapper subprocess ms | 23,821.493 | 29,950.582 | aggregate not host/model waiting |
| #189 measured test subprocess ms | 20,301.061 | 21,854.812 | measured subprocess only |
| #189 B3 context resolve calls/output | N/A | 182 / 14,742 bytes | context calls observable, context tokens unknown |
| #191 matched B commands/repeats | 160 / 33 | 277 / 52 | descriptive, no causal comparison |
| #191 matched D commands/repeats | 242 / 93 | 472 / 152 | descriptive |
| #191 D mean elapsed seconds | 610.42 | 852.65 | queue/coordination/grading confounds |
| #191 bounded remediation rounds | 10 | 12 | review quality and coverage differ |

#190 had invalid worker context exposure and interrupted evidence; no matched causal result. #192 includes native command traces and nine valid historical receipts, but no complete runtime model read, repeated-discovery, dispatch/handoff, reviewer waiting, orchestration or cost telemetry. Record these as UNKNOWN rather than extrapolate subprocess durations or bytes. Required mechanical/precommit/current native gate and independent reviewer are REQUIRED; changed tree, scope, config, command, or required-case proofs are LEGITIMATE_REVALIDATION; exact compatible verification and inventory are REUSABLE; duplicate full diff-scope where current matching inventory already supplies the fields is AVOIDABLE_DUPLICATION, with actual parity/timing witness below. Do not classify all identical argv as avoidable. Rank the measured guard/subprocess opportunities ahead of live overhead hypotheses by observed direct cost; no complete critical-path attribution.

Baseline deterministic route controls (released same binary SHA256 012FFD32313EE4918787B9B9D4B5B6E65D7BD061A9866ECE3C5418E786806C73, independent reviewer executed actual native calls): A diff-scope then review-inventory vs B inventory only when immutable base/target/options and required output fields match. Five paired replications, alternating order for each scenario; all 30 calls RC0.

| Scenario | A ms (five values) | B ms (five values) | Mean A/B | Reduction |
| --- | --- | --- | --- | --- |
| M LOW, base 28f4f281 / target f76637b | 254.8784,250.1844,256.3026,241.9871,245.1969 | 124.4603,127.4449,120.8443,124.9810,123.8278 | 249.70988 / 124.31166 | 50.22% |
| XXL CRITICAL, base 97b3ad1 / target edb9a9c | 484.7763,486.1246,484.1483,469.6360,489.5170 | 251.7984,238.9544,234.7044,236.5247,240.8135 | 482.84044 / 240.55908 | 50.18% |

All five runs per scenario produced exact matching inventory outputs, 13 overlapping size/risk/specialist/verify/final/behavioral fields and identical union of unit paths versus diff review files. CRITICAL case preserves 77 review paths, 9,084 lines, 18 units, lockfile noise, full verification, nine behavioral dimensions, final and architecture/security specialists. L1 specialists come from inventory, not plain diff. Median A/B M 250.1844/124.4603, sample SD 6.1321/2.3740; XXL 484.7763/238.9544, SD 7.66775/6.69917. Across both scenarios command count 20->10; no mechanical, applicable symbol, delta or reviewer gate skipped. This is narrow route wall/command savings on same released binary, not a measured whole workflow or candidate code speedup. Iteration delta with prev-sha is distinct and not replaceable by cumulative inventory.

F03: native disposable Git fixture, frozen installed v2.9.9 executable, direct commands git diff --cached --name-only, git diff --cached --check -- expected.md, b3 guard precommit --allowed-paths expected.md. Actual four controls without modifying the campaign Git index:

| Case | Staged set | Whitespace RC | Native precommit RC |
| --- | --- | ---: | ---: |
| Empty | none | 0 | 1 (nothing staged) |
| Wrong path | wrong.md | 0 | 1 (undeclared staged path) |
| Valid | expected.md | 0 | 0 |
| Trailing whitespace | expected.md | 2 | 0 |

Raw fixture results SHA256 BD47E7F59BF4C6AF59C2A9185DC8AB044D49DFE561266AF0CB141CAFE6CCDBCD. Neither check substitutes for the other. For multi-file required scope, compare exact staged path set (not only allowed subset); then whitespace check; native precommit with require-verify-receipt/expected-cmd/relevant-paths binds exact staged snapshot. Existing guard is sufficient; no new enforcement layer or historical receipt fabrication.

F04: sanitized command execution trace; prior v3 evidence remains historical, active continuation has its own exact evidence. All routes execute under the owner-approved outer Ship lifecycle; canonical command definition read alone is not execution.

| Logical command and definition | Route / task | Actual native evidence | Status |
| --- | --- | --- | --- |
| [b3-ship](../../commands/b3-ship.md) | old run resume at f76637b, linked plan continuation | resolve-run 0, run-check 1 (9 valid, historical worktree attention); new-run/resolve-run 0 | EXECUTED |
| [b3-plan](../../commands/b3-plan.md) | T010 v4/v5, independent plan review | plan-check 0; v4-v3 global invalidation; v5-v4 selective pending invalidation; verify-run/precommit 0 on plan amendments | EXECUTED |
| [b3-audit](../../commands/b3-audit.md) / [b3-research](../../commands/b3-research.md) | F01-F04 read-only, isolated agents | source checks; exact baseline diff/inventory 0, route comparison 30/30 RC0 | EXECUTED |
| [b3-debug](../../commands/b3-debug.md) | F01/F03 distinguish root cause from symptoms | native T011 verify-run RC1 (child RC101, linker missing, retained), corrected process env RC0 (48028 ms, receipt SHA256 8D984819896AC6C22C5259037E3760D71477B95EEF46AF9010B4861BBCA3DC4A); four native disposable F03 controls above | EXECUTED |
| [b3-verify](../../commands/b3-verify.md) | T010/T011 | exact receipt/precommit RC0; successful T011 log not exposed; source-selected test count not represented as actual emitted count | EXECUTED |
| [b3-review](../../commands/b3-review.md) | T010/T011 | independent plan and pre-code accounting review ACCEPT; no formal cumulative native ledger acceptance | EXECUTED |
| [b3-implement](../../commands/b3-implement.md) | T013 eligible after v5 | check-wave RC0, native dispatch T013#1 recorded; implementation and verification pending this checkpoint | EXECUTED (admission only) |
| [b3-refactor](../../commands/b3-refactor.md) | no demonstrated structural extraction yet | no invocation or substitute claim | NOT_APPLICABLE |
| [b3-review-loop](../../commands/b3-review-loop.md) | cumulative final candidate not yet frozen | no final review/ledger claim | NOT_APPLICABLE (pending) |

Subsequent tasks append actual route/exit/evidence history in private continuing checkpoint and final report; historical logical commands not retroactively upgraded.

### Wave 13 revalidation boundary

Independent review at 6baa716 retained this frozen descriptive cohort, actual trace and staged-path correction; no new causal claim. Native v9 revalidation reruns the existing precommit selector on the current scoped source and report. F08 config/host equivalence remains open for T021 and T025. No historical timing measurement is replaced.

### F08/F09 delta revalidation (v11)
Static-analysis guidance changed after the prior staged-proof task, so the exact current precommit test selector is rerun. Earlier raw workflow timing, path/whitespace controls and rejected attempts remain historical; no new benchmark claim. Native F08/F09 proof-specific input and capacity preflight obligations are separately recorded.

### v12 final tier-contract revalidation
The exact full candidate found canonical wording drift; bounded T021 correction 8b4247a restores original FULL equivalence and F01/F08 safeguards within 6498/6500 B. Actual targeted tier and static controls passed, native static 38/38. The watched static-analysis reference changed; independently reviewed current scope requires actual native precommit revalidation. Earlier measured counts and receipt/path controls retain their own historical identity; no new benchmark claim.
