# v2.9.9 T001 - Synchronization and baseline identity

## Released baseline

- Repository: [hptbee/b3_Harness](https://github.com/hptbee/b3_Harness).
- [PR #183](https://github.com/hptbee/b3_Harness/pull/183) merged 2026-12-29 16:50:56 UTC; original reviewed candidate `6356539da1ffdb7509457cdebe97a3a0cebf3dcd`.
- Actual merge and origin/main at synchronization: `97b3ad1afb6527fdb4062861bf77936067d4a997`, tree `4a8fee5cda84d14f1e3e13ed4e056d3c7dd05f6a`, equal to the reviewed candidate tree. Merge parents `ae6927fe74deffe57dc6d99993fcf8aa9caa243c` and `6356539da1ffdb7509457cdebe97a3a0cebf3dcd`.
- Remote annotated v2.9.8 tag object `f2cbb769817fc4f56e93662b33489d342fe2cb63`, peeled exact merge. [Stable Latest release](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.8) published 2026-12-29 17:41:12 UTC, not draft or prerelease.
- Windows x64 executable 8,288,768 bytes, SHA256 `4775632a29a0eaaef2d5aec6a38c91289f968ffe0354fe8dfe7b89e7d32ebe6c`; checksum manifest 97 bytes, SHA256 `251142ff725c0af74747b0b115a2ca610b7a60d3f82f867110fce359107636f0`. Actual published downloads, digest, version and isolated official bootstrap verified, no global installation changed. Windows only prebuilt; Linux source-built and validated, macOS not verified.
- Exact postmerge verification: one full Windows 869/869; 73/73 required selectors, 41/41 gate outcomes and 28/28 packaging checks, native actual receipt PASS/VERIFY_VALID (`a516bcff1b429c3b201df8026a1fb7b048ed865de17f1e70fe20e17416f86529`). Linux one full 884/884, six ancillary gates, 18/18 package outcomes. These are historical evidence, not current v2.9.9 acceptance.
- Historical v2.9.7 ledger SHA256 `9334aa1b1842159798a50fa07145ed0b52bb1ae98e5c7a4d2430b348e32237ad` (7/12); historical v2.9.8 ledger SHA256 `f057ebc6b04e9fdb2cdef4b0309f7c4674f654b08da69a56d7303da8b6822791` (6/12). Preserved historical files, no reset, retarget, manual mutation or reuse/reset for this campaign. Previous owner exceptions expired with their release; no inherited governance, macOS or verification exception.

## Synchronization

Read-only Git remote ref and GitHub PR/release observations confirmed the exact baseline and no existing remote release/v2.9.9 branch or cumulative PR. Fetched origin/main and v2.9.8 tag. Local main advanced only after ancestry verification; original checkout remained on its existing branch, unrelated worktrees and changes preserved. A dedicated clean integration worktree was created on `release/v2.9.9` at the exact baseline SHA/tree. Package/lock version remains 2.9.8 until T026; pinned Rust MSRV 1.75.

Validation commands (safe.directory was per invocation): `git ls-remote origin refs/heads/main refs/heads/release/v2.9.9 refs/tags/v2.9.8 'refs/tags/v2.9.8^{}'`; GitHub PR #183 and release readback; `git merge-base --is-ancestor`; `git rev-parse HEAD HEAD^{tree} origin/main`; `git status --porcelain`. All required identity reads succeeded. No force push, history rewrite, or deletion.

## Preserved product and campaign decisions

R01 unsupported Git administrative boundary handling; R02 configuration writer ownership and valid optional-layer behavior; R03 complete GitHub file/status evidence; AC8 empty nested configuration marker versus verified enclosing Git topology, legitimate nonempty/unsafe/explicit paths retained. V298-COMPAT-01 read-only project missing .b3 rejects personal writer (fail-closed compatibility limitation; future DX assessment). No change to existing quality/evidence semantics merely for speed.

T001 disposition: exact release and branch baseline synchronized, durable project memory updated. Review and verification remain independent. T002/T003 establish historical execution and accepted plan. Wave 1 begins with actual duplicate execution prevention and review-ledger continuity; subsequent work is bounded by the accepted plan. Sole cumulative Draft PR targets main; no Ready, merge, tag, publication or hosted Actions. Live IDE workflows optional; macOS applicability follows general policy without inherited owner deferral.

## Independent Wave 0 baseline readback

After the combined initial documentation commit d8a136ba14f70a6bd8ea3b0e99bb5e7e520cbb1b, an independent read-only audit rechecked Git remote main and the v2.9.8 annotated tag/peeled commit: main and peeled both 97b3ad1afb6527fdb4062861bf77936067d4a997; tag object f2cbb769817fc4f56e93662b33489d342fe2cb63. Remote release/v2.9.9 was the original combined documentation commit. The frozen Git tree independently resolved to 4a8fee5cda84d14f1e3e13ed4e056d3c7dd05f6a. GitHub release metadata re-readback was published, not draft/prerelease, exactly Windows executable (8,288,768 B, provider SHA256 4775632a29a0eaaef2d5aec6a38c91289f968ffe0354fe8dfe7b89e7d32ebe6c) and checksum file (97 B, provider SHA256 251142ff725c0af74747b0b115a2ca610b7a60d3f82f867110fce359107636f0). Previously downloaded actual public assets were independently rehashed and matched both provider digests. No fresh installation or historical full tests were required for this identity audit. The native scoped receipt checks this audited document and exact frozen tree, not historical product tests; substantive historical acceptance derives from the independently authenticated release evidence.
