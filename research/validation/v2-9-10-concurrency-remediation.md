# v2.9.10 F05: Windows configuration and review dispatch concurrency

## Original exact-head failures (retained)
- v298_r02_concurrent_cli_waiter_survives_optional_directory_cleanup: Windows config write-lock unsafe diagnostic; 333 pass / 1 fail / 565 unexecuted; prior exact target selector 3/3 passed. Original receipt and log retained in Draft PR #192 history.
- v245_r03_atomic_dispatch_decisions_concurrency_and_budget_enforcement: expected IN_FLIGHT RC2, received actual root lock busy RC1; 692 pass / 1 fail / 206 unexecuted; prior exact target selector 3/3 passed. Historical exact interleaving not captured.

## Reproduced configuration mechanism and correction
Disposable native Windows metadata benchmark, 2048 real create_new/unlink cycles with four readers synchronized by a barrier: 520 observations where successful regular-file metadata was immediately followed by PermissionDenied. Actual log SHA256 B3824457A64F568DA84826CE8CD08D41A0A1ECC8F629EFED64A5F3A071F63DF2. A second leaf Boolean lookup previously classified transient Windows deletion as unsafe. Earlier 12 concurrent real native CLI pairs on fixture copies retained both distinct configuration fields and removed only their owned locks (24/24 RC0; raw log 1D2EB7BCF85E0304ABCB5EEA7C35CDBF3DEB015554D607981E639A8A712D95A5).
Correction uses one typed leaf inspection per attempt and full fail-closed validation of the parent and ancestors; exclusive create_new, bounded contention, nonregular/reparse denial, token ownership and cleanup remain unchanged. Isolated proposed patch tests 2/2, existing sibling lib 3/3, prior exact config selector 1/1, clippy lib RC0. Deliberate negative mutation restoring duplicated leaf access RC101, then restored proposal 2/2 RC0. Independent scoped patch review ACCEPT. These are isolated proposal results; native task receipt and final exact HEAD verify actual integration.

## Dispatch distinction
Four real four-child fixture waves: one NEW RC0 and three IN_FLIGHT RC2 per wave; all 16 outcomes correct. One bounded 12-child wave reproduced exact busy RC1 diagnostic while verified owner still alive, one NEW, ten IN_FLIGHT, one busy, dispatches 1, passes_used 0; raw SHA256 BE6BA549E9FA4357F726EB1518C3205AF64C67B66EB13EEEA8722AB272E81651. Deterministic actual native held-lock barrier: contender RC1 at 5499ms, holder live, ledger/coord state and lock bytes unchanged; after release holder NEW RC0, dispatches=1, spent=0, lock absent. Raw SHA256 22F538B4DE49201A999DD460E53F4807D77FAC96107FF2DBE88FADA826168118.
This demonstrates a genuine bounded-busy failure can be correct. Original four-child exact failure not reproduced under normal fixture load; cause remains UNCONFIRMED. No production dispatch lock change, timeout inflation, test weakening or retry loop. Add deterministic unit negative control: actual root holder and native update RC1, unchanged ledger/coord/token; after release same update IN_FLIGHT RC2, unchanged bytes. Keep original four-worker assertions.

## Residuals
Historical bootstrap transient remains unconfirmed; no speculative runtime patch. Actual current exact native full verification after frozen HEAD, and real ledger recheck, remain T018. Preserve negative results and accounting.


## Integrated targeted verification
Actual integrated Windows focused unit selectors: F05 config 2/2 RC0 (log DE80F195FAF95F7384FF55A5CA3893F888120146D99F5FE0C6A05BAE39B92329); root busy negative 1/1 RC0 (BE53C2AA517D5880BC987ED3E71BED779A8693927C96523B5FB9143DBF543D04); v298_ lib siblings 6/6 RC0 (EE3F42E09B225A2590FF0BA5FEB41EE9B97752FF1E8D83113B0A91520F5C004A). Review convergence exact original four-worker and v245_n02, v245_r01, v245_n03, v297_reconcile_active_bugbot each 1/1 RC0. Independent integrated diff ACCEPT; production code only config.rs, ledger.rs test-only 52 lines. Native T020 primary selector/receipt and commit recorded in checkpoint; no full candidate PASS claimed.

v10 sequencing-only contract revision: integrated source from 2ce5b5b retained; actual primary v298_r02 direct reinspection 2/2 PASS, then native receipt revalidation under v10. No production change, full final proof still required.

### v12 current source revalidation

Independent current source reinspection ACCEPT: final 001eb0d retains F05 config/dispatch and lock protections; the changed runs.rs code is the separately reviewed lifecycle identity/legacy transition correction. The following actual current targeted controls ran without weakening original assertions; exact historical transient causality limits still apply.

- lib v2910_f05_config_lock: RC0, test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 247 filtered out; finished in 0.05s, 5569ms, SHA256 53CDF55091C2C4A2D3A54618C1A30C150AA9BCAACC744663171959C3B32CE8EC
- lib r004_bugbot_redispatch_preserves_existing_coord_blockers_when_not_completed: RC0, test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 248 filtered out; finished in 10.86s, 10970ms, SHA256 4974430D0728D03A1F2E5AAB638F500869100F7600F7AA7CDEC5D0987BF0CA40
- lib v298_: RC0, test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 243 filtered out; finished in 3.34s, 3404ms, SHA256 9C4B4017683AC0F22A76F76E6D0DDCF97F69D91FB1A5E56363789332FA39D581
- review_convergence_acceptance v245_r03_atomic_dispatch_decisions_concurrency_and_budget_enforcement: RC0, test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 78 filtered out; finished in 12.60s, 12667ms, SHA256 82B91A95877FABCBFE49074FBF2D2FB1311EBC837EB6E9C9EE980EA8D060ED9F
- review_convergence_acceptance v245_n02_cross_ledger_coordination_reset_isolation_and_independent_targets: RC0, test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 78 filtered out; finished in 22.48s, 22546ms, SHA256 3BA349B01A06D02FE15746E36FAC0DC7BE07CF18B2589B35F7E8CFB52759201C
- review_convergence_acceptance v245_r01_late_bugbot_response_ownership_and_attempt_identity: RC0, test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 78 filtered out; finished in 17.04s, 17102ms, SHA256 D6C2F304AF01717976594CEC5509296A91E66B5FB1DAAEEB2816EBEAD8293875
- review_convergence_acceptance v245_n03_bugbot_state_transitions_and_budget_boundaries: RC0, test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 78 filtered out; finished in 39.85s, 39912ms, SHA256 3EEA23420DD7FA58461F8188AE4C6A9B10FC44B0F8BFF73A9FD5BC426D575AEF
- review_convergence_acceptance v297_reconcile_active_bugbot_dispatch_preserved: RC0, test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 78 filtered out; finished in 5.88s, 5945ms, SHA256 D60FED0BADDFF4619FD7F74749BF931224120245DB86D91A6E9554F40DB5E0E8
