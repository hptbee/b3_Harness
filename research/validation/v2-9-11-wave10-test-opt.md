# v2.9.11 Wave 10 — Test Execution Optimization (T029–T033)

Status: **IMPLEMENTED & VERIFIED** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Deliverables & Dispositions
- **T029 (Impact-based test selection, `src/guard/scope.rs` — IMPLEMENTED):** Added deterministic `derive_suggested_test_targets` emitting `suggested_test_targets=<csv|full|none>` in `b3 guard diff-scope`:
  - Returns `full` whenever `recommended_verify_scope=full` or on non-test JS/TS/unknown stacks without proven consumer closure (fail-closed).
  - Returns `none` for noise/clean or ordinary docs-only diffs.
  - Maps Rust integration tests (`tests/<stem>.rs` → `cargo-test:<stem>`), Rust source modules (`src/hook/*` → `cargo-test:hook_integration`, `src/adapters/*` → `cargo-test:adapters_and_hosts`, `src/guard/ledger.rs` → `cargo-test:review_convergence_acceptance`, etc.), and TS/JS/React/Vitest test files (`*.test.ts(x)`/`*.spec.ts(x)` → `vitest:<path>`).
- **T030 & T032 (Test execution deduplication & verification result reuse — ALREADY_SUFFICIENT):** Existing `VerifyExecutionClaim`, `--reuse-from auto`, `scope_satisfies` (`scoped <= batch <= full`), `prefilter_reuse_candidate`, shared `TreeFingerprintMaps`, and stale/subset/skipped rejection controls verified in `T003`/`T010`/`T018` and full locked suite `T048_FINAL_1b0db3a_v2.verify` (`VERIFY_PASS`, 755.33s on `1b0db3a`).
- **T031 & T033 (Dependency-aware parallel execution & resource-aware concurrency — VERIFIED):** Single-invocation multi-target Cargo batching (`cargo test --test hook_integration --test adapters_and_hosts`), bounded 6-thread execution (`CARGO_BUILD_JOBS=6`, `--test-threads=6` eliminating the 20-thread `gh_exec` PID-file race), and `parallel.max_concurrency` `auto`/bounded validation verified in `config_and_routing`.
