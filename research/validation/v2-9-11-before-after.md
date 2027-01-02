# v2.9.11 T021 — Matched before/after evaluation

Status: **COMPLETED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx` on candidate `99adcb0` (base `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, v2.9.10).

## Immutable identities
- **Baseline:** v2.9.10 commit `3b849e6f8e3dc87bd6a5c7330284b3f689573b74`, tree `78fb6cdb788bc8496dcac5c1a8e6db319ba4b830`, published Windows binary SHA-256 `5eb36963c1eaf41d133898208d7f6fd22ea2ce0107ea4b327a73b4b0e34acb8b`.
- **Candidate:** `release/v2.9.11` commit `99adcb0` (containing T015 `36284fd` and T016 `02cf809`), Rust `1.100.0` (MSRV `1.75.0`), offline locked Cargo, 6 build jobs.
- **Telemetry boundary:** Runtime LLM tokens/cost remain `UNKNOWN` (never inferred from static bytes).

## Matched before/after comparison

| Area / Metric | Baseline (v2.9.10) | Candidate (v2.9.11) | Observed Delta / Disposition |
| --- | --- | --- | --- |
| **F05: Second-checkout attach with tracked `.b3/home`** | Refuses without `--force` (RC 1); `--force` dirties tracked `.b3/home` | Succeeds RC 0 without `--force`; writes gitignored `.b3/home.local`; tracked `.b3/home` and Git index **0 bytes changed**; emits `LEGACY_POINTER_NOTICE` + `git rm --cached .b3/home` | **Resolved** (`v2911_t015_` PASS; 39/39 `adapters_and_hosts` PASS) |
| **F05: Missing pointer target diagnostic** | `B3Home directory invalid or missing: <product_root>` (hides broken pointer) | Identifies exact broken pointer file (`.b3/home.local` / `.b3/home`) and missing target path | **Resolved** (RC 1 preserved) |
| **F06–F08: Hook `verify`/`status` with missing binary** | Reports bare `VERIFY_OK` (RC 0) with no binary-availability warning | Preserves structural `VERIFY_OK` (RC 0) + reports `effective=NOT_READY(MISSING_BINARY: ...)` and `live=NOT_VERIFIED` + actionable `fix:` command; rejects UNC paths before `symlink_metadata` | **Resolved** (`v2911_t016_` PASS; 26/26 `hook_integration` PASS) |
| **Wave 2: Material-tree review invalidation** | 0/4 retained on material change; 4/4 on same-tree; 0 unsafe reuse | Unchanged (`0%` reduction on material deltas; `0` unsafe reuse) | **`NOT_DEMONSTRATED`** — heuristic import grouping is not a complete dependency-closure proof (INV1 preserved) |
| **Wave 3: Impact-based verification & reuse** | `REUSE|LOCAL|BATCH|FULL` + `VerifyExecutionClaim` + `scope_satisfies`; Node/TS fixture LOCAL −26.5% mean wall time, Vitest LOCAL −5.42% (descriptive) | Unchanged; mandatory `FULL` triggers preserved | **`ALREADY_SUFFICIENT`** — zero unsafe downgrade |
| **Wave 4: Plan fingerprint & task invalidation** | 0/75 false invalidations on noncontract changes; exact transitive invalidation | Unchanged | **`ALREADY_SUFFICIENT`** — no redundant graph engine |
| **Wave 5: Adaptive review depth & budget** | Risk-derived tiers + `adapt-capacity` + `EXPLICIT_CAP_RESTRICTION` + atomic Bugbot reservation | Unchanged | **`ALREADY_SUFFICIENT`** |
| **Static always-on context (`b3 context measure --strict`)** | `13,567 B`, 0 warnings | `13,567 B`, 0 warnings | **0 B growth** (invariant met) |
| **Commands / Cargo dependencies / Unsafe reuse** | 14 commands / 0 deps / 0 unsafe reuse | 14 commands / 0 deps / 0 unsafe reuse | **Preserved** |

## Hypothesis accounting (INV6)
The Master Plan's speculative percentage hypotheses (`50%` review invalidation, `30%` full reduction, `50%` task invalidation, `30%` repeats) are **not claimed as achieved**:
- Task invalidation (`T004`/`T011`) and verification tier reuse (`T003`/`T009`/`T010`) already satisfied all safe selective cases in v2.9.10 without over-invalidating noncontract edits.
- Material-tree review invalidation (`T007`) was honestly dispositioned `NOT_DEMONSTRATED` rather than introducing unsafe heuristic reuse.
- Concrete, verified improvements were delivered in Wave 6 (`T015` F05 portable local pointer + missing-pointer diagnostics; `T016` F06–F08 configured-vs-effective hook readiness diagnostics) with zero regressions and zero unsafe reuse.
