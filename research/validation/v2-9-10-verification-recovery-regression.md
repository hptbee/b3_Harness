# F10 native status diagnostics: partial regression evidence

Status: independently reviewed read-only implementation only; recovery mutation not implemented, T028/T029 incomplete.

The candidate was built on Windows under the locked offline toolchain. Native CLI regression selector v2910_f10_verify_recovery_status_is_read_only passed: 1 passed, 0 failed, 0 ignored, 190 filtered, execution 1.01s; compile 10.61s, exit 0. This is one actual test with multiple controls, not a full suite. The debug binary SHA256 is 161DF44688A74D91C1979019AB2D5CCAA0830FD7DCB51311417F9A234D3E57CD (2.9.9, development binary; not published; release-profile build recorded separately below). Formatting check exited 0.

The disposable CLI fixture checks zero claims, destination/execution claims and validated digest/root, legacy ambiguity, malformed filename/token, selected namespace separation, rejected mutation, no destination creation and unchanged claim bytes. No liveness or receipt proof is inferred. Two independent source reviewers found an overstrong consistency description: repeated ownership class may conceal pointer generation changes. Corrected to explicit coarse, namespace-scoped, non-atomic observation and independently accepted. A supplied path is only a native case-folded hash match; it is not proof of the original spelling.

The broader process interruption, all-writer proof, actual recovery transactions, concurrency, idempotence and post-recovery worktree/backup controls remain NOT_VERIFIED. No successful recovery or mandatory native T018 verification is asserted.

## Additional current Windows checks

- Existing v299_t009_active_claim regression selector: 2/2 PASS, 0 failed/ignored, 189 filtered, 11.62s; existing resume visibility and current adoption/prune controls.
- Clippy offline locked all targets with -D warnings: RC0, 5.24s. Actual rustc 1.75.0 (82e1608df), locked offline all-target check: RC0, 6.84s, existing test-only redundant Write import warning (not modified).
- Strict always-on context: 13,567 bytes, warnings 0. Static-analysis normalized document remains 6,498 bytes.
- Independent code and document review accepted the status-only scope and corrected diagnostic wording. Attempt association when a valid native attempt exists is not specifically demonstrated by the new fixture; no mutation semantics are verified.

- Locked offline Cargo metadata: RC0, version 2.9.9, zero dependencies. Locked release build: RC0 (1m45s), development release-profile binary 8,663,552 bytes, SHA256 DAFFA77190D1AFBD85BA03B5EF1D2A936C69B9F09373CB3B69143B68C75D9189. No release/tag/install publication.
- Static canonical contract and anti-bloat selector: 1/1 PASS, 37 filtered, 0.01s. Together with the new status and two existing admission tests, four targeted tests passed; not the full suite.
