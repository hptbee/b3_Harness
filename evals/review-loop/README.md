# Review-loop evals

Scenarios (`42` YAML cases across `8` folders) for **`review-loop/spec.md`**, **`review-loop/strategy.md`**, and **`review-loop/hierarchical.md`**. Manual judge for prompt cases until an automated loop runner ships; deterministic inventory, ledger, and eval schema gates are exercised by `cargo test --test eval_contracts` and native `b3` integration tests.

| Folder | Cases | Question |
| --- | ---: | --- |
| `false-positive/` | 8 | Is speculative noise, unconfirmed redundancy, LOC-only style blocking, or `INTENTIONAL COMPLEXITY` treated as confirmed/deleted? |
| `false-convergence/` | 2 | Does the loop fake a PASS? |
| `tool-failure/` | 2 | Failed tools → INCOMPLETE? |
| `iteration-limit/` | 2 | Exhausted budget → INCOMPLETE; repeat-finding strategy switch without counter resets |
| `finding-lifecycle/` | 3 | Do status and severity≠confidence hold; bounded validation of high-impact `SPECULATIVE` hypotheses |
| `adaptive-sizing/` | 9 | 6-tier T-shirt sizing (`XS`..`XXL`), delta re-review, hierarchical `L0`–`L4` cohesive unit bounds, adaptive perspectives `A..E`, behavioral coverage, and decoupled risk specialist dispatch |
| `quality-gate/` | 3 | LOW remaining + blockers gone + tests PASS → PASS; non-contract unit edit invalidates `cross_unit_tree_hash`; simplification cannot weaken correctness/assertions |
| `orchestration/` | 13 | One trigger vs stop-after-first-review; `b3-review` stays single-pass; Reviewer/Fixer dispatched separately; specialist skip vs hot-path; fix-cycle residue & Delete→Simplify→Optimize; remove conflicting logic over layering guards; advisory heuristics vs confirmed blockers; `SINGLE_AGENT_LIMIT` honesty; first-pass multi-defect discovery & 9-surface sibling remediation |

Each YAML file includes `scenario`, `expected_outcome`, and `failure_mode`.

Validate: `cargo test --test eval_contracts`
