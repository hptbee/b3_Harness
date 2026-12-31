# B3 Harness v2.9.9: Dot-only exploratory benchmark (18 submissions)

Owner-authorized X1-X3 subset of separate 54-attempt exploratory cohort, 36 deferred;  not pooled with PRs #189 or #190 historical runs. All accepted tasks are high-risk S-sized miniatures, not measured XL workloads. No claim of fully blind context. One attempt per model/task/arm, 9 matched pairs, no within-cell sample SD. All six participants in a task are launched before exposing any outcome; prior-context exposure checked and documented.

Baseline exact release commit edb9a9ce2e2a6c2deac459bf51a638800291db5d; tree 95e9a9eee853e31ee8396cec077d027d8681f67b; Linux binary SHA-256 17adfc5c894812711628c0e6d5ff8fdc62f1c2162b694c0d739c24028b693ac3. Local WSL, Dot native agents only, no Codex/Work tasks or CLI. Exact models Astra gpt-6.2-astra, Sol gpt-6.2-sol, Terra gpt-6.1-terra, Medium.

## Calibration and frozen task design

| Task | Intended difficulty | Public | Hidden | Supplemental | Starter | Reference | Alternative | Mutants rejected | Manifest SHA-256 |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| X1 | EXTREME | 3 | 12 | 8 | 1/23 | 23/23 | 23/23 | 15/15 | 0601551d0e6009e9fd7afa1cf81731594d9b84f78f4644d9857b44e31a3e4a9a |
| X2 | EXTREME | 3 | 7 | 9 | 0/19 | 19/19 | 19/19 | 15/15 | c9cbffb075017aae8c2aa37887ec6b09ab19127c3081111263e6bbd859232808 |
| X3 | EXTREME | 3 | 7 | 9 | 2/19 | 19/19 | 19/19 | 16/16 | c9be827aefa5899e79b4ca7c834ad5118bba89ca3f062c28145897a9ca85da1d |

Independent design review and mechanical calibration required before freeze; no participant pilot or claim of demonstrated ceiling/floor absence. Intended difficulty and actual B3 scope are separately reported.

## Primary and secondary outcomes

First-submission fully passing acceptance (B), final acceptance (D), actual independent review, bounded remediation, A/B/C/D evidence. 100-point original category weights; masked human allocation where feasible, not certified blind. Equal budgets and toolchain; no prior results or sealed scores shared with participants. Report all 18 identities, no cherry-picking, actual failures and resource blockers distinct; no inferred token/cost telemetry. Report matched differences descriptively; no within-cell sample SD or causal claims.

Manifest SHA-256 67a96f7b38cc3f759047f1f5d199102401fc55d9f65ed4cb7b2b1b8de596ee33, 154 frozen file identities; planned ledger SHA-256 80f41318b3f28ec4fc42b6519ca448ab60efe9f47b8257692e04a9e42051dad9.

At freeze: 18 planned, 0 complete. Raw evidence private. No changes to B3 production, no release/merge/Actions.
