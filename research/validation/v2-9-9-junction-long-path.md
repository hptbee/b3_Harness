# v2.9.9 Windows junction-length correction

## Confirmed failure and bounded characterization

The exact v12 integrated candidate `45e94c6f48b8b6054b0d404ec5dfb95cdca22bce` failed its actual full Windows native verification (891 passed, 3 failed of 894 across 16 suites; native RC1 / child RC101, child 918817 ms, zero ignored/measured/filtered). Two independent failures were structural top-level guard-module count contracts. The third was `v299_t005_equivalent_execution_ownership_signal_barrier`, which reached an actual Windows native `create_dir_link` fixture call and failed before checking its unchanged link-rejection behavior. The failed destination path measured 280 characters. Native directory creation succeeded, then the direct Win32 handle open reported OS error 3.

The identical frozen integrated source passed the exact unchanged ownership selector with a verified private neutral shorter temporary root: 1/1, child 10.55 s, wall 10639 ms, RC0. Expected comparable destination length was approximately 206 characters. This isolated a real path-length-sensitive behavior; merely shortening the fixture is not the remediation.

A new direct native Windows unit control in `src/adapters/common.rs` then confirmed the helper itself fails on valid local paths beyond 260 characters. The short junction and existing-destination rejection succeeded first. The valid 302-character mixed-separator destination failed at the raw handle-open step (RED RC101, 0/1, wall 3542 ms). The original product helper was unchanged for that RED witness.

## Narrow native correction

The Windows implementation now opens the newly created directory using the Rust standard file-opening path machinery and Windows `OpenOptionsExt`, which provides extended-length native path handling without canonicalizing/following the new junction leaf. It preserves the same native access mode, share flags, open-existing disposition, `FILE_FLAG_BACKUP_SEMANTICS` and `FILE_FLAG_OPEN_REPARSE_POINT`. The existing target buffer and `DeviceIoControl` operation remain unchanged; the owned file handle closes by RAII, and error cleanup remains limited to the created directory. No new dependency, global path setting, filesystem privilege change, or shortened assertion.

The direct test exercises actual short, long local mixed-separator and already-verbatim destinations, existing-destination rejection and preservation of an unrelated target marker. Existing 8.3/long-name target equivalence and multibyte path-root boundary controls remain unchanged. Legitimate relative and existing verbatim/UNC path handling is delegated to the standard native path conversion rather than manual reconstruction; actual UNC share execution was not performed.

## Actual targeted verification

Windows pinned Rust 1.100.0; locked/offline Cargo, private local fixtures, file-only Git transport. On the isolated repaired source:

| Control | Result | Child suite time | Wall |
| --- | --- | --- | --- |
| Direct adapter tests `cargo test --offline --locked --lib adapters::common::tests:: -- --test-threads=2` | GREEN 3/3, RC0 | 0.01 s | 3040 ms |
| Exact original ownership fixture `cargo test --offline --locked --test guard_security_and_behavior v299_t005_equivalent_execution_ownership_signal_barrier -- --exact --test-threads=4` | GREEN 1/1, RC0 | 10.62 s | 15524 ms |

The exact ownership fixture was rerun using the original failed long temporary-root location, not the shorter diagnostic root; all original assertions remained intact. No duplicate full execution was performed on this local correction. The complete historical failed receipt/log are preserved; mandatory cumulative verification applies to the final integrated revision.

Raw SHA-256 (stdout; stderr), retained in private local campaign evidence:

- Frozen short diagnostic: `9f7b5225ee29bb055b8b6427acaf1d6824fe58b267e2054b17d1b5829013740b`; `1bbf65a74c8759547747b579c217f40b9a2e45e40c3249688af688a9f5c09cb8`.
- Direct RED: `07decb090dc6d1283d29a65222f317af29096b8f353c7ad35afce1de8390cba4`; `9fc17d83982c132708eca722eb9fe45d2dbe71c8648631cd6b03d007a8c7fafd`.
- Direct GREEN: `7d840bad5dba46fc4dd25f5b374d7081178b6a2c615ec22fbb4e88dd6e2a66d3`; `d428c97b38fe75d32ee4595fe8788b3eb4639a46b9994806c976417c23f98f28`.
- Original-long-root GREEN: `ba01b3a7f98e31ee356111c9dc5233ab40d45b1d64a81d5774ca916ee16c211b`; `ec61fdc6d0c2da64ded9f51eb11e487ca34a05fd16f6bc3019d56777a734d93e`.

An initial new-test string-literal syntax error was corrected before the direct runtime RED; it is not counted as product failure. Source-only and exact-integrated final independent review remain separate.
