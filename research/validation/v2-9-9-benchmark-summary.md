# B3 Harness v2.9.9 — Benchmark report index

**Status:** report-only consolidation of the three separately scoped benchmark campaigns, at the owner's request. The released v2.9.9 source and binary remain unchanged. This does not restart any benchmark, publish private evidence, certify release readiness or authorize a new release.

## Read the reports separately

| Report | Planned / observed | Actual measured scope | Status |
| --- | --- | --- | --- |
| [Primary ten-repeat Native vs B3](v2-9-9-primary-benchmark.md) (PR #189) | 360 / 360 first submissions | 343 XS, 17 S | Completed descriptive small-task experiment |
| [HARD / VERY HARD / EXTREME](v2-9-9-hard-extreme-benchmark.md) (PR #190) | 270 planned; historical and independent restart epochs below | S/M reference changes; some L pilot/candidate scopes | Paused, incomplete; no final comparative conclusion |
| [Dot-only 18-attempt exploratory subset](v2-9-9-dot18-exploratory.md) (PR #191) | 18 assigned, 16 completed, 2 blocked | S/M HIGH; no XL observations | Closed with limitations; 36 other exploratory identities deferred |

The cohorts use different tasks, context-isolation conditions, scoring availability, remediation and timing definitions. **Do not pool their scores, timings or counts as one experiment.** First-submission acceptance, named-case outcomes, exact common final review, combined final acceptance and formal B3 ledger acceptance are distinct measures.

## Observed results

- Primary: 356/360 submissions passed all applicable preregistered checks (5,936/5,940 checks). B3 plan coverage increased by 18/360, 20/360 and 12/360 clusters for Astra, Sol and Terra; known review-root recall 327/330 Native vs 329/330 B3. Functional improvement not demonstrated; four sparse-array failures, three Terra B3 and one Terra Native. Summed first-freeze elapsed B3 overhead was 39.7%, 7.4% and 41.1% respectively. These repeated small synthetic tasks do not establish large-task performance.
- HARD–EXTREME: checkpoint 5 historical cohort retained 47 completed artifacts, 1 timeout, 7 blocked, 5 prepared undispatched and 210 pending. Context exposure invalidated certification of independent comparisons. The separate restarted epoch's last documented checkpoint records 1 COMPLETED, 5 BLOCKED due workspace credits, 264 PENDING. No quality-zero imputation for infrastructure blocks; no five-repeat overall result. Preserve both epochs as historical evidence, not as replacements for the Dot-only cohort.
- Dot-only: 17 observed B submissions passed all named cases and mechanical acceptance; all 16 observed D snapshots passed named cases. Seven matched D pairs had combined acceptance Native 2/7, B3 5/7 (four B3 wins, one Native win, two ties). Two B3 wins reflect distinct common-review verdicts on mechanically passing artifacts; one reflects scope rejection and one reflects unavailable Native review. These are operational wins, not four demonstrated code-quality improvements. On eight matched B pairs, mean elapsed 119.54 / 181.13 seconds (Native / B3); seven matched D pairs 610.42 / 852.65 seconds, remediation rounds 1.43 / 1.71. The 100-point comparative grade was unavailable because masking/independence could not be established. Seven final B3 verification receipts were valid; two current-snapshot ledger checks passed, one after D, not proof of a full historical lifecycle.

## Interpretation and next investigation

B3 provides observable verification and governance evidence and the primary experiment shows modestly improved plan coverage. None of these reports establishes general functional improvement, lower review churn, net execution speedup, token or cost savings, large-task/XL efficiency, or causal component-level benefit. Runtime token and cost telemetry was **NOT_EXPOSED**. The most informative next investigation, before spending on additional runs, is to compare the preserved review inventory and capacity initialization chronology against the released [manual capacity planning guidance](../../review-loop/hierarchical.md#manual-capacity-planning). Fresh S/M HIGH candidates with more obligations than the cap are not automatically eligible for growth-based adaptation. Separate capacity feasibility, actual review coverage, and context isolation; do not waive or reset ledger requirements.

All three reports retain their original historical observations and hashes. Only sanitized report content is published. Raw logs, sealed oracles, hidden tests, candidate solutions and private artifacts remain private. No production logic, dependency, version, tag, release or hosted Actions configuration changes are included.
