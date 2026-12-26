# Decision 028: v2.9.5 Research Closure and Deferred Optimizations

**Date:** 2026-12-26

**Baseline:** `origin/main` at `b099771d37630f86ebbe38b2f440d99c5cd365e5` (Cargo package `2.9.4`; released `v2.9.4` at `a6447eb2f6c89ccb8bc0cdb3ee05df426d6ba64a`).

**Historical experimental baseline:** `bf31a9c2a8865eda91f29366348a4f181bedfc2b` (paired synthetic Windows experiments for T004 and T005).

**Status:** ADAPT (v2.9.5 research closure and conditional deferred optimization dispositions only — NOT a release, version bump, or production implementation commitment).

## Question and scope

What v2.9.5 work is integrated on `main`, what do the controlled synthetic Windows experiments establish for deferred optimization candidates T004 and T005, and what remains deferred for v2.9.6+ or later validation? This record closes the v2.9.5 research wave using canonical paired-measurement statistics and static/merged baseline provenance. It complements [decision-026](decision-026-capability-assessment-validation-and-deferred-work.md) (capability assessment, validation boundaries, and post-v3.0 deferrals) and [decision-027](decision-027-core-maintainability-structural-simplification.md) (v2.9.6 internal core maintainability track) without duplicating their full matrices.

Follow the [research methodology](../../docs/research-methodology.md) and [evaluation boundaries](../../docs/evaluation.md): distinguish merged implementation, synthetic Windows measurements, and unverified live host outcomes.

## v2.9.5 closure (integrated scope on `main`)

The planned v2.9.5 implementation scope is complete on `main` across three merged PRs and is **pending release validation** (v2.9.5 is **not** published or released):

| Item | Merged PR / SHA | Integrated scope and evidence boundary |
| --- | --- | --- |
| **T001** | [#123](https://github.com/hptbee/b3_Harness/pull/123) (`bf31a9c`) | Reuses identical full-scope hashes within the same immutable snapshot in the review ledger; preserves independent evidence validation and freshness invariants. No unsupported lifecycle-wide performance claims. |
| **T002** | [#124](https://github.com/hptbee/b3_Harness/pull/124) (`6321ddc`) | Clarifies route ownership (`L0`–`L3`), adaptive execution guidance, brief reuse and freshness, and authorization/capability preservation across workflows. Actual live host efficiency remains `UNKNOWN / NOT_VERIFIED`. |
| **T014** | [#125](https://github.com/hptbee/b3_Harness/pull/125) (`b099771`) | Clarifies review charge accounting, manual capacity advisory, fresh and resumed ledger guidance, and exact-cap/exhaustion semantics in review docs. No runtime budget redesign was introduced. |

## Canonical statistics methodology

All T004 and T005 summary figures below are derived deterministically from the unmodified Wave 3 raw paired CSV datasets under canonical F08 conventions (excluding the predetermined 5 warmup pairs per scenario before calculation):

- **P95 percentile convention:** Uses `R-7` inclusive linear interpolation (Hyndman & Fan Type 7, `h = (n - 1) * p`) rather than Wave 3's nearest-rank index. Reported P95 figures therefore align with the canonical F08 output without any change to raw measurements (for example, `first-hit-5` `404.44 ms -> 424.71 ms` vs nearest-rank `409.66 ms -> 426.87 ms`; `all-invalid-5` `300.04 ms -> 314.11 ms` vs nearest-rank `301.94 ms -> 315.82 ms`).
- **Marginal median difference:** Reported absolute and relative median changes use the difference of marginal medians (`median(A) - median(B)` and `((median(A) - median(B)) / median(A)) * 100`).
- **Paired-difference bootstrap 95% CIs:** Computed for the median of paired differences (`d_i = A_i - B_i`) using `B = 10,000` paired resamples per scenario with a deterministic per-scenario SHA-256-seeded Mulberry32 PRNG and `R-7` `[2.5%, 97.5%]` quantiles.

## T004 research decision — DEFER PRODUCTION IMPLEMENTATION (conditional v2.9.6+ candidate)

**Disposition:** **DEFER** production implementation; retain as a conditional v2.9.6+ candidate.

**Measured evidence (canonical Windows synthetic paired experiment, 10 scenarios, 280 measured pairs / 560 measured executions, 5 warmup pairs excluded per scenario, 10,000-resample paired-difference median bootstrap 95% CIs):**

- **Confirmed mechanism:** Repeated Git configuration resolution occurs during multi-candidate reuse checks (`git config` calls reduced from `4..26` to `2` in later-hit and all-stale scenarios).
- **Applicable later-hit / all-stale gains:** Measured median improvements ranged from **8.03% to 21.32%** on applicable synthetic cases (`middle-hit-5` `8.03%` / `48.81 ms`, `all-stale-5` `11.49%` / `97.49 ms`, `last-hit-5` `11.99%` / `102.69 ms`, `last-hit-10` `14.82%` / `216.25 ms`, `all-stale-10` `14.92%` / `219.86 ms`, and `last-hit-25` `21.32%` / `734.98 ms`, all with paired-difference 95% CIs excluding zero).
- **Minimal single/first-hit benefit:** Common single-candidate and first-hit cases showed negligible median change (`one-fresh` `0.37%` / `2.16 ms`, CI `[-5.07, 12.46] ms`; `first-hit-5` `0.08%` / `0.30 ms`, CI `[-5.01, 2.66] ms`).
- **Regression and sample-size caveats:**
  - `missing-only` regressed by **-2.40%** (`-2.23 ms` marginal median diff; paired median `-2.33 ms`, 95% CI `[-4.02, -0.62] ms`, excluding zero).
  - Common-path tail latency regressed at P95 (`first-hit-5` **+5.01%** from `404.44 ms` to `424.71 ms`; `all-invalid-5` **+4.69%** from `300.04 ms` to `314.11 ms`).
  - The largest stress point (`last-hit-25`, K=25) used a reduced sample count (`n=10` pairs vs `n=30` for primary scenarios).
- **Workload and correctness uncertainty:** Real-world distribution of candidate counts and hit positions is `UNKNOWN`, and policy freshness and fallback semantics are not yet settled for production reuse.

**Conditions before revisiting:** Any future design must explicitly distinguish authoritative Git configuration results from transient, invalid, or missing configuration fallback behavior, and verify that common/missing paths do not regress. Do **not** bundle unrelated `CTX-005` work with a future T004 change.

## T005 research decision — HIGH-PRIORITY CONDITIONAL v2.9.6 OPTIMIZATION CANDIDATE

**Disposition:** **DEFER** from v2.9.5; promote as a **high-priority conditional v2.9.6 optimization candidate** gated on correctness contract resolution.

**Measured evidence (canonical Windows synthetic paired experiment, accepted `run-002`: 13 scenarios, 390 measured pairs / 780 measured executions, `n=30` pairs and 5 excluded warmup pairs per scenario; rejected `run-001` with 2 warmup executions and 0 measured executions retained in provenance and excluded from statistics):**

- **Confirmed mechanism:** Duplicate exact-scope tree fingerprint acquisition occurs between identical anchor and scope evaluations.
- **Stable eligible improvements:** Across all 7 eligible scenarios, median runtime improved by **34.77% to 38.23%**, saving **148.32 to 185.25 ms** (`large-same-check` `34.77%` / `149.79 ms`, `medium-dir-check` `34.94%` / `150.76 ms`, `small-same-check` `36.82%` / `158.06 ms`, `large-dir-check` `37.30%` / `177.13 ms`, `small-same-overwrite` `37.54%` / `148.32 ms`, `small-same-cold` `37.67%` / `148.42 ms`, `small-dirty-stale` `38.23%` / `185.25 ms`; all paired-difference 95% CIs exclude zero).
- **Process reduction:** **6 or 7 Git process starts** were removed per invocation in tested eligible cases (`16/2 -> 10/1`, `15/2 -> 9/1`, and `18/2 -> 11/1`).
- **Ineligible and existing reuse-mode paths unaffected:** Across the 6 ineligible / existing reuse-mode scenarios (`large-reuse-one`, `large-reuse-two-late`, `large-anchoronly-check`, `large-disjoint-check`, `small-reuse-miss`, `large-reuse-two-first`), relative changes stayed within **-0.35% to +1.92%** with all 95% CIs spanning zero.
- **Evidence boundary:** These results apply only to the measured Windows command paths; no lifecycle-wide speedup claim is made.

**Unresolved design question (must be answered before production implementation):**

> *What authoritative observation and freshness contract permits reuse between identical anchor and scope acquisitions?*

**Required correctness clarifications before committing to implementation:**

1. **Snapshot ownership:** Which layer owns and bounds the lifetime of the observed tree state.
2. **Observation equivalence:** How Git index, working-tree, and revision observations are captured and compared without hiding concurrent or dirty-state drift.
3. **Error and diagnostic ordering:** Preserving deterministic failure modes, exit codes, and diagnostics when either observation would fail.
4. **Coverage equivalence:** Proving exact path/scope equivalence so narrow or anchor-only reads cannot satisfy broader scopes.
5. **Independent evidence responsibilities:** Ensuring reuse never weakens verification freshness or independent review/receipt provenance.
6. **Existing shared fingerprint maps:** Defining the relationship with existing shared fingerprint maps so state is neither duplicated nor silently widened.

Do not commit to production implementation until all six correctness requirements are satisfied and backed by regression coverage.

## Other deferred and closed research items

The remaining items from the v2.9.5 research wave stay deferred or closed as recorded below (see also [decision-026](decision-026-capability-assessment-validation-and-deferred-work.md) and [decision-027](decision-027-core-maintainability-structural-simplification.md) for broader validation and maintainability tracks):

| Item | Disposition | Rationale / condition to revisit |
| --- | --- | --- |
| **T003** | DEFER (low-impact) | Insufficient expected impact to justify churn; revisit only with profiled bottleneck evidence. |
| **T006** | DEFER (evidence hold) | Hold pending stronger empirical evidence of need and safe invariant boundaries. |
| **T007** | DEFER (unresolved assessment) | Theoretical consistency concerns remain unresolved; require concrete design proof before action. |
| **T008** | DEFER (host field validation) | Requires live host field validation under the v2.9.6/v2.9.7 validation tracks (`UNKNOWN / NOT_VERIFIED` today). |
| **T009** | DEFER (scheduler measurement) | Requires real scheduler/orchestration measurements before designing changes. |
| **T010** | DEFER (low-impact allocation) | Low-impact allocation optimization; defer unless profiling demonstrates a material hotspot. |
| **T011** | DEFER (conditional hardening) | Conditional synthetic review hardening; revisit if review-loop evidence exposes a concrete gap. |
| **T012** | DEFER (benchmark interpretation) | Keep benchmark interpretation disciplined and optional; no standalone benchmark campaign required. |
| **T013** | CLOSED (intentional compatibility) | Observed behavior is intentional compatibility and layered enforcement; no change planned. |
| **T014 (native budget advisory)** | DEFER (future consideration) | Documentation clarification merged in #125; any native CLI budget advisory remains a future consideration only if operational friction is demonstrated. |

## Limitations and consequences

- This decision records closure of v2.9.5 research and implementation scope on `main` (`b099771d37630f86ebbe38b2f440d99c5cd365e5`); it does **not** release or tag v2.9.5, bump `Cargo.toml`, or verify Linux/macOS or live host runtime behavior.
- Synthetic Windows paired measurements for T004 and T005 do not establish cross-platform savings, live provider token reductions, or end-to-end lifecycle speedups; unmeasured live outcomes remain `UNKNOWN / NOT_VERIFIED`.
- No production code, schemas, CLI contracts, or always-on context budgets are altered by this decision. Future v2.9.6 work on T005 (and conditionally T004) must satisfy their stated correctness gates before merging.
