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
