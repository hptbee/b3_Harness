# v2.9.11 T018 — Real Vitest producer/consumer proof

Status: **VERIFIED (runner-neutral `b3-test-results-v1` schema ALREADY_SUFFICIENT)** under authoritative Ship run `20270102-1054-v2911-adaptive-governance-dx`.

## Real React/TS/Vitest producer-consumer evidence
- **Pinned runner & fixture:** Windows isolated offline Vitest `5.1.2` (`39db22f5...`) + React/ReactDOM `19.2.5` SSR fixture (`7a387e2de426003fec5ae375541a9037ab71121f`, tree `7ff042a3...`) emitting runner-neutral `b3-test-results-v1` normalized JSON reports.
- **Independent semantic review:** `b3-reviewer` verified all 12 native `.verify` receipts, 12 `.raw.json` reports, both matrices, mutant logs, and `mutant/src/price.ts` (`ACCEPT`, no blocking findings):
  - **10 positive executions:** 5 `FULL` (35/35 cases, mean `1428.978 ms`, median `1432.4667 ms`) and 5 `LOCAL` (25/25 cases, mean `1351.482 ms`, median `1351.6593 ms`), all `VERIFY_PASS` RC 0 with exact required-case proofs and distinct raw report hashes.
  - **Deliberate mutant control (`Math.round` → `Math.floor` in `src/price.ts`):** `mutant_direct` passed 2/2 RC 0, while `mutant_consumer` failed RC 1 (3/5 passed, 2 real React SSR assertion failures: `'<span>0.62</span>'` vs `'<span>0.63</span>'` in fractional hook invoice and unchanged shared receipt).
  - **Limitation disclosed:** Windows `FULL` mutant was not executed; no live browser or IDE claim.
- **Native negative controls:** `cargo test --offline --locked --test guard_security_and_behavior v292_required_case_proof_portable_b3_schema_and_disambiguation` verifies stale, wrong-file, ambiguous/duplicate, missing-required, skipped, zero-selected, and valid-alternative rejection under `b3-test-results-v1`.

## Disposition
Existing runner-neutral `b3-test-results-v1` schema and native proof parser (`src/guard/test_proof.rs`) require no new production Vitest adapter.
