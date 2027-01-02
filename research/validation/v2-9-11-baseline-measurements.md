# v2.9.11 T006 — Baseline measurement freeze

Status: **FROZEN (2027-01-02)** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx` on `release/v2.9.11`. Prerequisites T001–T005 have authoritative native `VERIFY_PASS` receipts and independent reviews (including `b3-reviewer` `ACCEPT` of the T003 Windows React/Vitest supplemental evidence). Preserve all recorded cases, existing raw evidence and failures; never reinterpret an advisory guard output as actual product proof.

## Immutable source and environment identifiers

- v2.9.10 released commit `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, tree `78fb6cdb788bc8496dcac5c1a8e6db319ba4b830`.
- Published Windows executable SHA-256 `5eb36963c1eaf41d133898208d7f6fd22ea2ce0107ea4b327a73b4b0e34acb8b`; version `b3 2.9.10` (verified locally on takeover).
- Published Linux executable SHA-256 `d8fa6a483eb41bbb07acb8985715be234fc18d45988fbb62066b1cc97b49025d`; version `b3 2.9.10`.
- Local Windows, Rust `1.100.0` (MSRV `1.75.0` installed); build/test jobs 6; isolated fixture state, Git file-only transport, offline locked Cargo. No model/token telemetry exposed (`UNKNOWN`).
- Candidate comparisons must use identical fixture content/seed, exact comparable command, verified candidate binary and equivalent environment. Rebuild only candidate artifact; do not rerun the entire product suite for a scoped baseline comparison.
- Private raw handover custody: 13 independently hash-checked artifacts documented in [handover](v2-9-11-handover.md#5-evidence-custody) (including `v2911-wave1-baseline-native-evidence.zip` `2e4494c9...`, `native-ledger-baseline-evidence.tar.gz` `a29f3e5f...`, `v2911-t003-node-behavior-evidence.tar.gz` `d4aee522...`, `T003-vitest-supplemental-raw.zip` `dbb40011...`, `t005-dx-evidence.tar.gz` `88ca40cf...`).

## Frozen measurement matrix

| Cohort | Frozen executed baseline | Counter / oracle |
|---|---|---|
| T002 review reconciliation | 8/8 Windows `v297_reconcile_` selectors PASS + 14/14 Linux published-native reconciliation matrix (491 logged calls: 451 RC0, 1 RC1, 39 RC2), 8 capacity forecasts, 2 growth controls, 4 depth probes | Same-tree retains 4/4 reviewed units (globals stale); material/policy/graph/rename/delete/opaque changes retain 0/4; charges (`6/12`) & archive hashes (`14/14`) preserved; explicit cap restriction enforced. |
| T003 verification | 1/1 Windows `v299_verification_tiers_` PASS + 55/55 scope probes RC0 + 20/20 Linux Node/TS fresh runs (150/150 cases: LOCAL mean 1293.968 ms vs FULL 1760.069 ms; BATCH 1492.374 ms vs FULL 1781.275 ms) + 10/10 Windows React SSR/Vitest 5.1.2 runs (60/60 cases: LOCAL mean 1351.482 ms vs FULL 1428.978 ms, ~5.42% fixture-only; independently `ACCEPT`) | Producer-only mutant (`Math.round` → `Math.floor`) passes direct-only (2/2) while unchanged consumer & FULL catch 2 failures; stale/scope/case mismatches rejected; mandatory FULL triggers preserved. Missing Windows FULL mutant disclosed as limitation. |
| T004 reconciliation | 1/1 Windows diamond run receipt selector PASS + 45/45 Windows + 25/25 Linux + 5/5 owner-only plan probes RC0 + active dispatch/receipt controls (historical 45+25 setup failures preserved) | Noncontract version/title/scope-formatting/owner-prose/independent-add retain unaffected tasks; AC/cmd/scope/watched/shared-contract invalidate affected & transitive dependents; unknown/global conservatively widen; wrong dispatch owner rejected RC2. |
| T005 DX/context | 1/1 Windows attach selector PASS + 27 Linux B3 calls (22 RC0, 5 RC1) + 7 Git inspections; static context `13,567 B`, 0 warnings | Confirmed **F05** tracked absolute `.b3/home` portability gap across checkouts; confirmed **F06–F08** hook `verify`/`status` structural `VERIFY_OK` despite missing configured binary; config precedence & user-file/index preservation verified. Live IDE & stale Linux binary `NOT_VERIFIED`. |

Numerical targets in the Master Plan (50% review invalidation, 30% full, 50% task invalidation, 30% repeats) remain hypotheses, not pass gates. Five repeated timing observations are descriptive; matched before/after evaluation in T021 will pair identical fixtures and quiet environments.

## Adoption decision (evidence-gated)

Only confirmed material gaps with independent evidence warrant production edits:
- **Wave 2 (T007–T008):** Bounded incremental review invalidation only if independently provable dependency closure exists without elevating heuristic grouping to proof; otherwise retain conservative invalidation and document `NOT_DEMONSTRATED` with full 12-scenario discriminating controls.
- **Wave 3 (T009–T010):** Preserve mandatory FULL and existing `REUSE|LOCAL|BATCH|FULL` tiers; adopt only if a reproducible avoidable-FULL or duplicate-execution gap is proved.
- **Wave 4 (T011–T012):** Existing selective invalidation already covers measured noncontract changes; adopt only if a concrete noncontract formatting/prose over-invalidation gap is reproduced, preserving exact fingerprint schema and conservative unknown/global widening.
- **Wave 5 (T013–T014):** Audit adaptive depth/convergence guidance and budget headroom diagnostics against existing mechanisms first.
- **Wave 6 (T015–T017):** **Confirmed gaps to implement** — F05 portable local `.b3/home` pointer separation with legacy read compatibility and migration guidance; F06–F08 read-only configured-vs-effective hook/CLI binary readiness diagnostics while preserving structural exit codes/JSON compatibility; full lifecycle regression.
- **Wave 7 (T018–T020):** Real Vitest producer-consumer proof (`b3-test-results-v1`), optional preview pilot (or honest `DEFERRED` if no justified benefit), and bounded read-only recovery diagnostics evaluation.

No inherited v2.9.10 exception. No production changes were made prior to this freeze.
