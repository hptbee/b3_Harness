# v2.9.11 T010 — Proof-compatible verification reuse

Status: **ALREADY_SUFFICIENT** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Source audit & evidence
Inspected `src/guard/verify.rs` (`scope_satisfies` L533–550, `prefilter_reuse_candidate` L6080–6146, `verify_run_with_options` L8338–9090):
- **Hierarchy:** `scope_satisfies` enforces `scoped <= batch <= full` (`full` satisfies `batch` and `scoped`; `batch` satisfies `scoped`; `full` strictly requires `full`).
- **Cheap prefiltering & concurrency deduplication:** `prefilter_reuse_candidate` checks `schema`, `status`, `exit_code`, `command_sha256`, `env_hash`, `scope_satisfies`, `required_cases`, and `relevant_paths` coverage before Git tree hashing; `VerifyExecutionClaim` (`verify.rs:8338-8410`) prevents concurrent duplicate execution under `--reuse-from auto`.
- **Freshness & restamping:** Shared `TreeFingerprintMaps` snapshot across multiple candidates (`8537-8552`), read-path provenance freshness (`8678-8720`), parser/ownership checks (`8593-8673`), and in-place `plan_fingerprint` restamping without re-running (`8945`) are already implemented and tested.
- **T003 baseline confirmation:** Same-identity reuse returns `VERIFY_REUSED` (45.3 ms, 0 child execution); producer mutation returns `VERIFY_STALE` (RC 2); missing required cases return `VERIFY_CASE_UNPROVEN` (RC 1); batch-for-full returns `VERIFY_MISMATCH` (RC 1).

## Disposition & verification
- **Disposition:** `ALREADY_SUFFICIENT` — no production edits to `src/guard/verify.rs` or `workflows/references/static-analysis.md`.
- **Verification selector:** `cargo test --offline --locked --test native_core_behaviors v299_verification_tiers_preserve_scope_and_equivalent_execution` (PASS in authoritative run `20270102-1054-v2911-adaptive-governance-dx`).
