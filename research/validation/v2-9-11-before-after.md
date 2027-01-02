# v2.9.11 T021 — Matched before/after evaluation (F01 remediated)

Status: **COMPLETED & INDEPENDENTLY RECOMPUTED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## 1. Immutable identities & environment

| Field | Baseline (v2.9.10) | Candidate (v2.9.11) |
| --- | --- | --- |
| Git commit | `3b849e6f8e3dc87bd6a5c7330284b3f689573b74` | `734479aa51b16ea40689f1f48e70cca620979c09` |
| Git tree | `78fb6cdb788bc8496dcac5c1a8e6db319ba4b830` | `42d8e62046170a1d24223b38d630d22f6dbf2fce` |
| Release binary SHA-256 | `5eb36963c1eaf41d133898208d7f6fd22ea2ce0107ea4b327a73b4b0e34acb8b` (published v2.9.10) | `0c3192a9bf716e656b5301b47bdc920061e067641ca5954897ea5f161ecc1a62` (`cargo build --release --offline --locked`) |
| Build profile / toolchain | Release optimized (`b3 2.9.10`) | Release optimized, `rustc 1.100.0 (0ef1bc386 2026-11-09)` |
| OS / hardware | Microsoft Windows NT 10.0.26300.0, 20 logical CPUs, 31.77 GB RAM | Identical host, alternating serialized pairs |
| Cache / warmup protocol | 1 uncounted `--version` warmup per arm; warm binary page cache; 5 alternating matched repeats | Identical |
| Raw evidence JSON SHA-256 | `9b96462ab128b35db1126a08243df6c6700ddc0784d01efafa7c1262fa8265f4` (private scratch `f01_matched_raw.json`) | Identical |

Runtime LLM tokens and billed cost remain `UNKNOWN` (never inferred from static context bytes).

## 2. Matched 5-repeat release-vs-release measurements

All timings measured with `[System.Diagnostics.Process]` + `Stopwatch` (sub-millisecond resolution, no `Start-Process` polling floor). Sample standard deviation (`SD`, `n-1` denominator) computed over `n=5` repetitions.

| Scenario / Metric | Arm | Outcome / Count | Mean (ms) | Median (ms) | Min (ms) | Max (ms) | SD (ms) | Repeats | Verdict |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| **G. Portable install F05** (tracked `.b3/home` → different `B3_HOME`, no `--force`) | v2.9.10 | **0/5 PASS** (5/5 RC 1 refusal; 0 `.b3/home.local`) | 14.557 | 14.374 | 13.533 | 15.650 | 0.872 | 5 | Baseline fails fast |
| **G. Portable install F05** | v2.9.11 | **5/5 PASS** (5/5 RC 0; 5/5 `.b3/home.local`; 5/5 tracked `.b3/home` & Git index unchanged; 5/5 `LEGACY_POINTER_NOTICE`) | 51.429 | 51.412 | 50.462 | 53.106 | 1.051 | 5 | **RESOLVED** (+36.872 ms vs fail-fast RC 1 because candidate performs full attach & junction creation) |
| **H. Hook readiness F03/F06–F08** (`hook verify --host git`, `B3_BIN` stripped from `pre-push` only) | v2.9.10 | **0/5 detected** (bare `VERIFY_OK` RC 0) | 86.112 | 85.323 | 80.919 | 92.753 | 4.463 | 5 | Baseline misses partial broken hook |
| **H. Hook readiness F03/F06–F08** | v2.9.11 | **5/5 detected** (`VERIFY_OK` RC 0 + `effective=NOT_READY(MISSING_BINARY: pre-push ...)` + `live=NOT_VERIFIED`) | 88.024 | 89.285 | 82.181 | 94.643 | 5.353 | 5 | **RESOLVED** (+1.912 ms / +2.22% read-only metadata overhead) |
| **I. Static context budget** (`context measure --strict`) | v2.9.10 | 5/5 RC 0; `13,567 B`, 0 warnings | 21.480 | 21.506 | 20.960 | 21.829 | 0.360 | 5 | Baseline |
| **I. Static context budget** | v2.9.11 | 5/5 RC 0; `13,567 B`, 0 warnings | 21.380 | 21.758 | 20.039 | 22.555 | 1.001 | 5 | **PRESERVED** (0 B growth; −0.47% mean latency, within noise) |
| **E. Plan validation** (`guard plan-check`) | v2.9.10 | 5/5 `PLAN_OK` (23 tasks) | 14.964 | 14.988 | 13.910 | 15.850 | 0.709 | 5 | Baseline |
| **E. Plan validation** | v2.9.11 | 5/5 `PLAN_OK` (23 tasks) | 14.159 | 14.375 | 13.390 | 14.811 | 0.614 | 5 | **PARITY** (−5.38% mean latency, within noise) |

## 3. Reused frozen Wave 1 evidence (unchanged subsystems)

Per Master Plan §5.1, where production code in `src/guard/{ledger,scope,verify,plan,runs}.rs` was intentionally unchanged (`NOT_DEMONSTRATED` or `ALREADY_SUFFICIENT`), frozen Wave 1 raw evidence remains valid and is not fabricated or duplicated:

| Metric / Subsystem | Baseline (v2.9.10) | Candidate (v2.9.11) | Delta | Repeats | Verdict |
| --- | --- | --- | --- | ---: | --- |
| **A. Review invalidation** (`ledger.rs`) | 4/4 retained on same-tree; 0/4 on 13 material/policy/graph/rename/delete/opaque mutations; 0 unsafe reuse | Identical (`T007.verify` `v297_reconcile_` 8/8 PASS) | `0%` | 14 scenarios + 8 Rust tests | `NOT_DEMONSTRATED` (conservative invalidation retained per INV1) |
| **B. Review Ledger charges** | `6/12` preserved across all 14 archive cases; `adapt-capacity` `12→32`; `EXPLICIT_CAP_RESTRICTION` enforced | Identical (`T008`/`T014` PASS; campaign ledger initialized `cap=12`, `spent` tracked natively) | `0` charge drift | 8 forecasts + 2 growth + native ledger | `ALREADY_SUFFICIENT` |
| **C/D. Impact verification & Node/Vitest fixtures** | Linux Node/TS LOCAL mean `1293.968 ms` vs FULL `1760.069 ms` (−26.5%, 20 runs); Windows React/Vitest 5.1.2 LOCAL mean `1351.482 ms` vs FULL `1428.978 ms` (−5.42%, 10 runs); producer mutant caught by consumer/FULL | Identical (`scope.rs`/`verify.rs` unchanged; `T009`/`T010`/`T018` PASS) | `0%` additional | 5/arm (frozen T003) | `ALREADY_SUFFICIENT` (mandatory FULL preserved) |
| **E. Task reconciliation** (`plan.rs`/`runs.rs`) | 0/75 false invalidations on noncontract edits; exact transitive invalidation; wrong dispatch owner rejected RC 2 | Identical (`T011`/`T012` PASS) | `0%` additional | 75 probes (frozen T004) | `ALREADY_SUFFICIENT` |
| **F. Repeated verification reuse** | Same-snapshot `VERIFY_REUSED` (`45.341 ms`, 0 child exec); stale/scope/case mismatches rejected | Identical (`T003`/`T010` PASS) | `0%` additional | Frozen T003 | `ALREADY_SUFFICIENT` |
| **False blockers / Missed defects** | 0 false blockers in controls; F05 tracked-pointer refusal (5/5) & F03/F06–F08 missing-binary blind spot (5/5) | 0 false blockers; F05 & F03/F06–F08 defects resolved (5/5 each); 0 unsafe reuse | **2 DX defect classes eliminated** | 5/arm | **VERIFIED** |

## 4. Original hypothesis evaluation (INV6)

| Hypothesis | Measured result | Disposition |
| --- | --- | --- |
| 50% reduction in review invalidation | `0%` on material-tree changes (4/4→4/4 same-tree, 0/4→0/4 material); no complete native dependency-closure proof without heuristic elevation | `NOT_DEMONSTRATED` |
| 30% reduction in full verification | `0%` additional beyond v2.9.10 (every `FULL` trigger in `scope.rs` protects a mandatory safety boundary; fixture-only LOCAL vs FULL already −26.5% Node / −5.42% Vitest in v2.9.10) | `ALREADY_SUFFICIENT` |
| 50% reduction in task invalidation | `0%` additional (`0/75` false invalidations already observed on v2.9.10 noncontract edits; denominator = 0 false invalidations) | `ALREADY_SUFFICIENT` (`NOT_APPLICABLE` denominator) |
| 30% reduction in repeated execution | `0%` additional (`VerifyExecutionClaim` and `VERIFY_REUSED` already eliminate duplicate same-snapshot execution in v2.9.10) | `ALREADY_SUFFICIENT` |
| Runtime token / cost reduction | Not exposed by host CLI | `UNKNOWN` |


---

## T045 — Expanded Campaign Matched Before/After Evaluation (13 Waves / 48 Tasks)

### 1. Frozen Candidate & Binary Identity
- **Baseline (published v2.9.10):** `3b849e6f8e3dc87bd6a5c7330284b3f689573b74` (`tree=78fb6cdb788bc8496dcac5c1a8e6db319ba4b830`), binary `C:\Users\NCPC\.local\bin\b3.exe`, SHA-256 `5EB36963C1EAF41D133898208D7F6FD22EA2CE0107EA4B327A73B4B0E34ACB8B` (release profile).
- **Candidate (frozen expanded v2.9.11):** `1b0db3a4ee374b8a0cd1df3daa32ad2600ff672a` (`tree=714ca7352709adbfd6e157204af56852c3716308`), binary `D:\Project\b3_Harness-v2.9.11\target\release\b3.exe`, SHA-256 `7D25B3B70CF1CE9F7C2F99ED66C2C3DCB6032C9E7A2644F49784FDB55825EA54` (release profile, `--offline --locked`).
- **Environment:** Windows NT 10.0.26300.0, 20 logical CPUs, 31.77 GB RAM, isolated sub-ms `Stopwatch` harness, 1 warmup + 5 matched repetitions per arm, zero concurrent background builds/tests.
- **Independent Statistical Verification:** `b3-reviewer` (T045 Statistical Evidence Reviewer) independently recomputed all 50 summary statistics (10 series × mean/median/min/max/Bessel `n-1` SD) from `t045_matched_raw.json` → **ACCEPT (50/50 exact match ≤ 0.001 ms)**.

### 2. Matched 5-Repeat Results (`S1`–`S5`)

| Scenario | Arm | Exit | Mean (ms) | Median (ms) | Min (ms) | Max (ms) | SD (`n-1`, ms) | Behavioral Delta | Verdict |
| --- | --- | --- | ---: | ---: | ---: | ---: | ---: | --- | --- |
| `S1_context_measure_strict` | Base (v2.9.10) | 0 | 20.331 | 20.245 | 18.991 | 21.652 | 1.031 | `always_on_total=13567 B`, `warnings=0` | Parity (`+0.111 ms`) |
| `S1_context_measure_strict` | Cand (`1b0db3a`) | 0 | 20.442 | 19.996 | 19.151 | 22.557 | 1.351 | `always_on_total=13567 B`, `context_routing=2952 B`, `warnings=0` | **0 B always-on bloat** |
| `S2_plan_check_48_tasks` | Base (v2.9.10) | 0 | 16.158 | 16.345 | 14.804 | 17.900 | 1.195 | `PLAN_OK: kind=ship version=3 tasks=48` | Parity |
| `S2_plan_check_48_tasks` | Cand (`1b0db3a`) | 0 | 15.725 | 15.816 | 15.148 | 16.269 | 0.436 | `PLAN_OK: kind=ship version=3 tasks=48` | **Parity (`-0.433 ms`)** |
| `S3_diff_scope_prev_sha` | Base (v2.9.10) | 0 | 618.668 | 618.855 | 607.088 | 632.243 | 9.098 | `delta_affected_modules`: absent; `suggested_test_targets`: absent | Baseline |
| `S3_diff_scope_prev_sha` | Cand (`1b0db3a`) | 0 | 620.448 | 621.108 | 610.591 | 635.540 | 9.813 | Emits `delta_affected_modules`, `delta_unchanged_modules`, `suggested_test_targets=full` (fail-closed) | **+0.29% latency for T024/T029 hints** |
| `S4_ledger_idempotent_replay` | Base (v2.9.10) | 0 | 455.813 | 456.328 | 450.684 | 459.946 | 3.553 | `passes_used = [2,2,2,2,2]` on 1 identical replay | Baseline |
| `S4_ledger_idempotent_replay` | Cand (`1b0db3a`) | 0 | 463.373 | 457.804 | 450.523 | 488.933 | 16.015 | `passes_used = [1,1,1,1,1]`, `idempotent_noop=true` | **50.0% charge reduction on identical replay** |
| `S5_run_check_resume_packet` | Base (v2.9.10) | 2 | 6076.924 | 6043.811 | 6000.188 | 6168.000 | 70.006 | `handover_*`: absent (`RESUME_ATTENTION`) | Baseline |
| `S5_run_check_resume_packet` | Cand (`1b0db3a`) | 2 | 6055.990 | 6066.159 | 6011.914 | 6112.598 | 42.447 | Emits `handover_branch`, `handover_head`, `handover_completed_tasks`, `handover_remaining_tasks`, `handover_auth_boundary=no_host_approval_transfer` | **Parity (`-20.934 ms`) + T042 handover** |

### 3. Hypothesis Dispositions (Expanded Campaign)
| Hypothesis | Measured Result | Disposition |
| --- | --- | --- |
| 50% reduction in review invalidation (`T007`/`T024`) | Cross-file dependency closure remains fail-closed; `diff-scope --prev-sha` now emits deterministic `delta_affected_modules` / `delta_unchanged_modules` for delta-only re-review routing (`T026`) | **NOT_DEMONSTRATED (unit-level) / IMPLEMENTED (delta-module routing)** |
| 50% reduction in duplicate ledger replay charges (`T028`) | `S4`: `2 -> 1` pass across 5/5 repeats (`(2-1)/2 = 50.0%`) strictly scoped to identical `REVIEWED` replay with `--idempotent` | **DEMONSTRATED (identical-replay scope)** |
| 30% reduction in full verification (`T009`/`T029`) | Mandatory `FULL` preserved fail-closed; `suggested_test_targets` maps localized Rust/Vitest targets and `none` for docs-only without weakening `FULL` | **ALREADY_SUFFICIENT + IMPLEMENTED (targeted hints)** |
| 50% reduction in task invalidation (`T011`/`T012`) | Existing native `plan-check` fingerprinting & DAG invalidation already selective (`0` false invalidations) | **ALREADY_SUFFICIENT** |
| Runtime token / cost savings (`T044`) | Static always-on bytes `13,567 B` (`+0 B`, 0 warnings); billed runtime tokens not measured | **UNKNOWN (runtime tokens never inferred from static bytes)** |


---

## R06 — Practical Matched Evaluation (`S6`–`S13`) on Final Remediated Candidate `aaa9543`

### 1. Frozen Remediated Candidate & Binary Identity
- **Baseline (published v2.9.10):** `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, binary `C:\Users\NCPC\.local\bin\b3.exe`, SHA-256 `5EB36963C1EAF41D133898208D7F6FD22EA2CE0107EA4B327A73B4B0E34ACB8B`.
- **Candidate (final remediated v2.9.11):** `aaa9543cfc4a747248e7f397ecd4795098ba05de` (`tree=23ad06ad39a85ff7bd427d9a2f0550e846b5334c`), binary `D:\Project\b3_Harness-v2.9.11\target\release\b3.exe`, SHA-256 `6F845C269EF4397FE2C93714E5513B2361B2CC1367764F950A02CEF97BA57B3F`.
- **Independent Statistical Verification:** `b3-reviewer` (Statistical Evidence Reviewer) independently recomputed all 30 summary statistics across `S6`, `S10`, `S13`, `S10` percentage deltas, and `S7`–`S13` functional controls from `r06_practical_raw.json` & `r06_s10_raw.json` → **ACCEPT (30/30 exact match ≤ 0.001 ms)**.

### 2. Practical Matched Results (`S6`–`S13`)

| Scenario | Baseline (v2.9.10) | Candidate (`aaa9543`) | Delta / Observed Behavior | Verdict |
| --- | --- | --- | --- | --- |
| `S6_delta_rereview` (4-module PR, 1-module delta, `n=5`) | Mean `617.306 ms` (Med `611.980`, SD `10.214`); no delta hints | Mean `616.628 ms` (Med `609.912`, SD `12.367`); emits `delta_affected_modules=src/components`, `delta_unchanged_modules=src/api,src/hooks,src/utils`, `delta_review_hint=widen_cumulative:full_verify_scope` | `-0.678 ms` parity + advisory module hints with fail-closed widening on 4-module `cross_module_blast` (2-module localized PR emits `advisory_path_groups_only` + `vitest-related:`) | **IMPROVED (advisory + fail-closed)** |
| `S7_finding_dedup_collision` (same-ID distinct defects + `DISMISSED (new)`) | Plain pass-through / prior `1b0db3a` dropped first `F001` | Preserves BOTH `F001:OPEN React sync` (`1`) & `F001:OPEN Missing API validation` (`1`), collapses exact duplicate, blocks `REVIEWED` on `F001:OPEN auth; F001:DISMISSED auth (new)` (`exit=1`) | `0` lost distinct defects, `0` false closures | **IMPROVED** |
| `S8_react_vitest_targets` & `S8b_r03_zero_test_control` | No JS/TS runner detection; **false `VERIFY_PASS` (`exit=0`)** on `0 passed; 5 filtered out` | Read-only Vitest/Jest/NodeTest detection (`vitest-related:` / `jest-related:` / `jest:` / `node-test:`); **`VERIFY_CASE_UNPROVEN: reason=zero_tests_executed` (`exit=1`)** on 0-test output | 100% false-PASS elimination on 0-test filters + runner-aware JS/TS test targeting | **IMPROVED** |
| `S9_verification_reuse` (`--reuse-from auto`) | Existing native reuse | Run 1 `VERIFY_PASS` (`213 ms`) → Run 2 `VERIFY_REUSED` (0 child exec) → Run 3 after edit `VERIFY_PASS` (`tree=13d74ce4 -> 55fb9515`) | 100% reuse on unchanged inputs; 100% invalidation on edit | **UNCHANGED (ALREADY_SUFFICIENT)** |
| `S10_serial_vs_batched_cargo_targets` (5 executed tests/arm, `n=5`) | Serial 2 invocations: Mean `5346.164 ms` (Med `5320.351`, Min `5270.539`, Max `5439.693`, SD `78.717`) | Single batched invocation: Mean `4551.870 ms` (Med `4573.691`, Min `4469.640`, Max `4653.354`, SD `79.613`) | **-794.294 ms (-14.86% mean, -14.03% median)**, exact 5 executed tests, 0 failures, 0 skips | **IMPROVED** |
| `S11_blocked_continuation` (4-task DAG, `T004` depends on `T001`) | Existing native DAG eligibility | `eligible=T001,T002,T003`; `T004` stays `WAITING_PREREQ(T001)` | Deterministic independent continuation validated (`exit=0`) | **UNCHANGED (ALREADY_SUFFICIENT)** |
| `S12_lightweight_vs_full_context` | `always_on_total=13567 B`, `warnings=0` | `always_on_total=13567 B` (`+0 B`), `warnings=0`; XS/S skips `19,356 B` on-demand Ship/routing docs | `static_file_bytes_only`; **`runtime_tokens=UNKNOWN`** (never inferred from bytes) | **UNCHANGED (0 B bloat) / UNKNOWN (runtime tokens)** |
| `S13_cross_agent_handover` (`run-check --resume-packet`, `n=5`) | Mean `6690.075 ms` (Med `6665.644`, SD `95.773`); `handover_*` absent | Mean `6592.446 ms` (Med `6585.591`, SD `131.131`); emits `handover_branch`, `handover_head=aaa9543...`, `handover_completed_tasks`, `handover_remaining_tasks`, `handover_auth_boundary=no_host_approval_transfer` | `-97.629 ms` parity + structured cross-agent handover contract | **IMPROVED (deterministic fixture)** |

---

## Option C — Permanent Review Ledger Remediation Matched Evaluation (`db91a61`, `n=5`)

Full raw timing & counts in [`v2-9-11-ledger-remediation.md`](v2-9-11-ledger-remediation.md). Arm A = published v2.9.10 (`SHA-256: 5eb36963...`); Arm B = Option C v2.9.11 (`db91a61`, `SHA-256: e8f38d72...`).

| Scenario | Published v2.9.10 | Option C v2.9.11 (`db91a61`) | Delta / Outcome |
| --- | --- | --- | --- |
| `W1` Pure unreferenced doc edit (6-unit Rust repo) | `6/6` invalidated (`0` reused, `7` mandatory); med `790.94 ms` | **`1/6` invalidated (`5` reused, `2` mandatory)**; med `1207.97 ms` | **`-83.33%` invalidated units** (`-71.43%` mandatory charges) |
| `W2` Rust leaf edit w/ direct + transitive consumers | `6/6` invalidated (`0` reused, `7` mandatory); med `840.15 ms` | **`3/6` invalidated (`3` reused, `4` mandatory)**; med `1262.32 ms` | **`-50.00%` invalidated units** (`0` missed consumers) |
| `W3` Referenced `include_str!` asset edit | `6/6` invalidated (`0` reused, `7` mandatory); med `864.41 ms` | **`3/6` invalidated (`3` reused, `4` mandatory)**; med `1201.57 ms` | **`-50.00%` invalidated units** (`0` missed asset consumers) |
| `W4` Global manifest `Cargo.toml` edit | `7/7` invalidated (`0` reused, `8` mandatory); med `775.92 ms` | **`7/7` invalidated (`0` reused, `conservative`)**; med `1092.13 ms` | **100% fail-closed parity** |
| `W5` Same-tier `L -> L` remediation deficit (`12/12`, `6` mandatory) | `LEDGER_CAPACITY_INELIGIBLE` (`NO_MATERIAL_SCOPE_GROWTH`, deadlocked); med `2595.09 ms` | **`LEDGER_CAPACITY_ELIGIBLE` (`mandatory_v1`, `12 -> 18`)**; med `2585.11 ms` | **Deadlock eliminated** (`0` Maintenance Exception, `-0.38%` med) |

---

## Option C Phase 2 — 3-Arm Matched Release-Binary Benchmark (`v2.9.10` vs Phase 1 `68544c1` vs Phase 2 `8c36aac`, `W1`–`W9`)

Measured on Windows with release binaries (`v2.9.10` `SHA-256: 5eb36963...`, Phase 1 `68544c1` `SHA-256: 7c0b2150...`, Phase 2 `8c36aac`/`70807df` `SHA-256: 2c97a074...`). Per-workload cycle/charge/block outcomes and timing notes are recorded in [`v2-9-11-ledger-remediation.md`](v2-9-11-ledger-remediation.md#7-c15-3-arm-matched-release-binary-benchmark-w1w9-windows).

| Workload | `v2.9.10` | Phase 1 `68544c1` | Phase 2 `8c36aac` | Summary Delta |
| --- | --- | --- | --- | --- |
| `W1` Isolated module fix (5 reps) | `12/12` (`0` reused / `4` inv) | `9/12` (`3` reused / `1` inv) | **`9/12` (`3` reused / `1` inv, `rem=3`)** | `-25%` charges, `-75%` inv vs `v2.9.10` |
| `W2` Multi independent fixes (5 reps) | `1/2` cycles (BLOCKED) | `2/2` cycles (`12/12`) | **`2/2` cycles (`12/12`, `0` blocks)** | Deadlock eliminated |
| `W3` Same-tier repeated remediation (5 reps) | `1/5` cycles (BLOCKED) | `4/5` cycles (`18/18`, BLOCKED `count=2`) | **`5/5` cycles (`21/22`, `rem=1`, `3` adapt)** | **Eliminates 2-transition deadlock** |
| `W4` Shared crate-root dep change (5 reps) | `12/12` (`0/4` reused) | `12/12` (`0/4` reused) | **`12/12` (`0/4` reused)** | 100% fail-closed parity |
| `W5` Five review-fix cycles (3 reps) | `1/5` cycles (BLOCKED) | `4/5` cycles (BLOCKED `count=2`) | **`5/5` cycles (`21/22`, `rem=1`, `3` adapt)** | **5/5 PASS + positive reserve** |
| `W6` Ten review-fix cycles (`XXL` 10u) | `1/10` cycles (BLOCKED) | `7/10` cycles (`33/33`, BLOCKED `count=2`) | **`10/10` cycles (`42/43`, `rem=1`, `5` adapt)** | **10/10 PASS (3rd–5th transitions)** |
| `W7` No-progress (fmt-only + `A->B->A`, 3 reps) | Blocked early (cyc 2) | **False grant (`12->15`, `0` stops)** | **`2/2` intentional stops (`0` adapt)** | **Closes Phase 1 anti-abuse gap** |
| `W8` Full-cap + 2 fixes + `Cargo.toml` bump (3 reps) | `1/5` cycles (BLOCKED) | `4/5` cycles (BLOCKED on bump) | **`5/5` cycles (`24/24`, `3` adapt, PASS)** | **Unblocks release-only bump** |
| `W9` Ceiling reached (3 reps, ceil `24`) | `1/6` cycles (premature) | `4/6` cycles (premature `count=2`) | **`6/6` valid (`24/24`, `4` adapt) + 1 ceiling stop** | **Intentional `MANDATORY_CEILING_EXCEEDED`** |
