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

Native scoped report receipt under Master Plan v3 checks the nonempty staged Markdown diff; substantive evidence and independent review above remain separate obligations. No prior fixture result is reclassified as a fresh production check.
