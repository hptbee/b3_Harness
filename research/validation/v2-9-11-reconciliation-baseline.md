# v2.9.11 T004 — Task reconciliation baseline

**Handover status (2027-01-02):** Independent baseline review ACCEPT, including owner-only supplement; native campaign task acceptance pending. Owner stopped implementation; no production changes or new review loop. Original dated characterization below is preserved.

Status: **BASELINE_COMPLETE / pending independent review and integration**. Exact released v2.9.10 tree 78fb6cdb788bc8496dcac5c1a8e6db319ba4b830, published Windows binary SHA-256 5eb36963c1eaf41d133898208d7f6fd22ea2ce0107ea4b327a73b4b0e34acb8b. Local Windows, Rust 1.100.0, six build/test threads, isolated fixture state.

`cargo test --offline --locked --test run_intelligence s03_selective_transitive_invalidation_diamond_dag -- --exact` RC0, 1 passed, no failures/ignored, 192 filtered, 6.925 s. Log SHA-256 23a440c119f597f28d502d7bad227f25b6192c662fd1cfa0f3ed764d33c27796. Actual run-level control: after altering T002 contract, T001/T003/T005 remain valid completed, T002 contract-fingerprint stale, T004 transitive execution affected; no unrelated invalidation. Receipts are genuine synthetic native echo proofs, not functional test coverage.

## Released binary plan matrix

Fixed diamond T001 -> T002/T003 -> T004 plus independent T005. Nine controlled plan variants × five observations of `b3 guard plan-check --repo-root <fixture> --plan-path <variant> --baseline-plan baseline.md` with no campaign completion declaration. Final 45/45 RC0. Initial 45 attempts intentionally retained as rejected unsafe/uncontained path observations after invocation setup error; these are not successful trials or product regressions.

| Change | Invalidated tasks | mean ms |
|---|---|---:|
| version only | none |5.6|
| title only | none |8.6|
| scope spacing only | none |5.0|
| T002 AC | T002, T004 |5.2|
| T002 verification command | T002, T004 |8.6|
| T002 scope | T002, T004 |5.0|
| T002 read-only dependency declaration | T002, T004 |8.4|
| remove dependency from T004 | T004 |5.0|
| add independent T006 | none among original tasks |8.8|

Actual reasons for changed T002: direct CONTRACT_CHANGED, consumer UPSTREAM_INVALIDATED(T002). T004 dependency removal: direct CONTRACT_CHANGED. T001/T003/T005 retained in T002 scenarios. Raw corrected matrix SHA-256 00e3973b82b986a5d01cab552e22d66cb4df3e84d04fc32efd4c1af7851c2194. Plan graph output does not alone prove receipt validity.

## Supplemental released Linux binary controls

Exact same release commit and tree; Linux x64 published binary SHA-256 `d8fa6a483eb41bbb07acb8985715be234fc18d45988fbb62066b1cc97b49025d`, matches the release SHA256SUMS; version `b3 2.9.10`. Cloud Linux disposable fixtures; explicit B3_HOME on matching released source, independent B3_STATE_DIR, no personal config or external Git transport. No actual campaign state was mutated. These are synthetic contract/control-flow observations, not measured real-project quality, macOS parity, or Windows timing. Do not pool timings across hosts.

Five additional variants × five observations of `b3 guard plan-check --repo-root <fixture> --plan-path <variant>-corrected.md --baseline-plan baseline-corrected.md` (watched and unknown variants append `--changed-paths src/schema.ts` or `--changed-paths src/unknown.ts`). Frozen graph: T001 → T002/T003 → T004, independent T005; T002 watches src/schema.ts and produces CONTRACT1; T004 consumes CONTRACT1. Expected sets specified before invocations. Initial 25/25 RC1 setup errors (MISSING_PRODUCER because a consumer contract lacked a producer) retained, corrected fixture maps T002 producer/T004 consumer; corrected 25/25 RC0 and expected sets match.

| Change | Direct invalidation | Transitive or additional reason | Unaffected | mean ms |
|---|---|---|---|---:|
| Plan changes explanation and version only | none | none | T001–T005 | 5.470 |
| Explicit changed watched path | T002 | T004 | T001,T003,T005 | 4.922 |
| Shared contract body | T002,T004 | T004 also upstream T002 | T001,T003,T005 | 5.236 |
| Unknown changed path | all 5 | CONSERVATIVE_WIDEN | none | 3.808 |
| Global invariant wording/material change | all 5 | GLOBAL_INVARIANT_CHANGED | none | 8.773 |

Corrected plan raw SHA-256 `177860511062427d69fb2245c0db1931edba7c3ea60e861797a38765373a54c4`; initial rejected fixture raw SHA-256 `1610fa3cb7c53526a045ca80e9b88ec15f85969d2718dc9ae3449d6921cbd6e9`. These are plan outputs only; no receipts associated with these variants.

## Actual isolated run-check/receipt controls

Create disposable Git repositories with repo-local identity (no remote), then native `new-run --namespace ship`, `resolve-run --run-id <id>`, `plan-check`, `run-dispatch --action record`, `run-check --host-workers worker-1=running --accept-result <native identity> --format json` and `run-check --resume-packet --format json`. The active fixture has T001 watched src/schema.ts and independent T002. Simulated host status is an explicit fixture input, not observation of a physical working agent. No manual dispatch or native receipt modification. Synthetic progress/plan inputs use the existing fixture contract.

| Active result-control | native RC | actual result |
|---|---:|---|
| Original dispatch identity | 0 | RESULT_ACCEPT; no stale tasks |
| Different submitted agent | 2 | RESULT_REJECT:DISPATCH_IDENTITY_MISMATCH |
| Change only independent T002 AC after plan bump | 2 | T001 RESULT_ACCEPT; T002 CONTRACT_FINGERPRINT_CHANGED; overall status legitimately nonzero |
| Commit actual changed watched schema content | 2 | T001 RESULT_REJECT:TASK_INVALIDATED(stage=execution); T001 STALE: committed change in watched_paths |
| Resume after watched content change | 2 | RESUME_ATTENTION; T001 active writer reservation retained and invalidated-needs-reset; no accepted completion |

Active run raw SHA-256 `7ff3707f5f309e932c2eb9d11edeab96c6297e99611a1301898804761ef93c1b` (9 invocations). No completed receipts expected in active fixture.

Second disposable run: T001 watches src/schema.ts, T002 depends on T001@integrated, T003 unrelated. Commit each owned file and execute native `verify-run --task-id <id> --verify-cmd 'echo ok' --receipt-path <task receipt> --relevant-paths <scope>[,src/schema.ts]` (watched path included for T001), three RC0 receipts. Native `run-check --format json` RC0 retained T001,T002,T003 initially. Commit actual schema type change from number to string; native run-check RC2 retained only T003, marked T001 STALE (watched path), T002 INVALIDATED(execution) and affected transitive T002:execution. Resume RC2 RESUME_ATTENTION/resolve_blockers, T001/T002 pending reset and T002 WAITING_PREREQ(T001). Independent T003 remains valid; original receipts not rewritten and no result was manufactured. Native raw SHA-256 `4c6e62181f17757e425c81b2177f418961db809bc3f61482dccb8fadf9959b27` (9 invocations). These are real native echo receipts, not behavioral coverage.

## Disposition

Existing dependency-aware invalidation covers the measured selective cases. Unknown/global widening and ownership rejection remain mandatory. The optional optimization remains evidence-conditioned: no safe missed closure or avoidable rerun established by this baseline. A changed, potentially material AC or shared contract cannot be considered harmless solely from wording; use the explicit noncontract Plan changes prose control. T011–T012 should compare against these frozen cases and preserve fingerprint compatibility, exact receipt/ownership checks and conservative fallback. No claim of measured general workflow acceleration. Actual Windows source diamond and Windows/Linux plan controls cover the selected scenarios; supplemental run controls are Linux-only, and broader cross-platform/source behavior, arbitrary real-world dependency closure, and exact persisted schema compatibility beyond this fixture remain unmeasured.

## Supplemental owner-only amendment control (AC1)

The same frozen diamond and pinned published Linux binary were used for five new invocations, changing exactly the descriptive T002 `owner: worker-a` field to `owner: worker-b` in the disposable plan. Command: `b3 guard plan-check --repo-root <fixture> --plan-path owner-amendment.md --baseline-plan baseline-owner.md`. All five observations RC0, zero invalidations, T001–T005 unaffected; mean 2.449 ms (individual 4.035, 2.337, 2.202, 1.929, 1.744). All five canonical contract fingerprints also match the earlier noncontract Plan changes variant. Native reason is unchanged effective fingerprint; no CONTRACT_CHANGED. Raw SHA-256 `b72662d6c562dfa930d9d99829783afd1bdd1022ca416bc358f1e8a3a681443c`.

This result does not show that changing an actual dispatch owner is harmless: `owner` prose is not a canonical task contract field, whereas the separate native wrong-dispatch-agent control rejects RC2 DISPATCH_IDENTITY_MISMATCH. Treat actual scope/ownership mutation or ambiguous authority conservatively, not as eligible for read-only prose-based reuse. This plan-only probe has no associated receipt and cannot permit reassignment. No production changes, state mutation in the real campaign, or duplicate prior tests. Existing baseline evidence retained.
