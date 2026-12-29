# T007 — v2.9.8 release preparation (unreleased)

Scope: [Master Plan](v2-9-8-master-plan.md) T007, functional integration parent 0b3801355d21dda015515bd23c86c364b4276705/tree30d820b7bd179812ed6e00b0ab17796358785687. Version-only freeze 5f4ca2a51092a097f6bb7199f19662405302605a/tree9bf520248536d8aeaaff0e6505afb40d3d5304f7 changes only Cargo.toml, Cargo.lock and the prepended Unreleased changelog. No source, installer, CI or installed host state change in this task. No publication, tag, release date or new public asset claim.

Cargo package and lock version 2.9.8; pinned Rust 1.100.0; existing MSRV 1.75; no new dependency, target, feature or schema. Locked offline Cargo metadata verifies package identity and zero dependencies. Changelog scopes F01–F04, AC4/AC5, F13 and portable fixture evidence, with no quantitative effectiveness or platform-readiness claim. Existing historical changelog entries are preserved. All six added relative evidence links exist.

Published availability remains [v2.9.7](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.7), exact tag commit 6e0523afe25e037a76e74c4488ae7110a3fdc35f. README, [adapter availability](../../adapters/README.md#release-availability), Codex and Antigravity pinned source-build guidance, [scripts](../../scripts/README.md), [CI architecture](../../docs/ci-architecture.md), both bootstrap scripts and configured workflows are byte-identical to parent. Their v2.9.7 pins intentionally refer to published artifacts, not the unreleased source package. Windows x64 is the existing published binary distribution; Linux/macOS source-build guidance remains accurate, not a claim of published assets. macOS applicability remains subject to T009, prior owner deferral for v2.9.7 only is not carried forward. Hosted Actions remain deferred; no hosted workflow invoked.

Windows published baseline bundle: b3-x86_64-pc-windows-msvc.exe, SHA-256 ABA06E1A3209D84F1DBAA0BD11C17C5F6F6C170550EEEA7BDB883BD545725102 independently recomputed from preserved release asset bytes and matched to preserved post-release SHA256SUMS.txt. Historical artifact used read-only. Candidate local bundle generated from the isolated version-frozen release build; candidate checksum is local evidence, not a published asset.

## Actual Windows locked version and package evidence

Pinned Windows Rust 1.100.0, isolated Cargo target and temporary profile: cargo metadata --locked --offline --no-deps --format-version 1 RC0 (SHA-256 8399E5B542742009A635EADC2D57695BDE7280BB38B6EDA5211D5D59CA27EA8A), cargo build --locked --offline --release --bin b3 RC0 in 2m43s (516FA38ACF72D6FFEDD78F9282E7922AFECEC58C5E2CB814F85C915093070E6A), actual candidate --version RC0 b3 2.9.8 (3D4A2E7F770A015E27406E830503035522ECC19466B2C034C8C3E9FE58F468F1). Candidate executable local SHA-256 28A29C49F94551C899893A6679F1DCD1142DF1E3FB5BF48F0887716CCFC5BD10; local ASCII SHA256SUMS.txt SHA-256 D3919EF85B7F7BBB4FD4F386D7337ECDE3E27F99F7C149B52CC1E538E70C57EF. These identify disposable test artifacts only.

Actual PowerShell bootstrap script called as an independent process, with flags -ReleaseDir, -InstallDir, -Target x86_64-pc-windows-msvc, explicit -Version v2.9.7 or v2.9.8, -DryRun or -Rollback as applicable. Separate temporary candidate/fresh/main install and negative bundle directories, no global PATH or installation changes. Every row independently verifies actual active and backup SHA-256 and active --version, plus expected negative diagnostics.

| Operation | Exit code | Active version after | Backup |
| --- | --- | --- | --- |
| Published old dry run | 0 | absent | absent |
| Published old fresh installation | 0 | 2.9.7 | absent |
| Candidate fresh dry run | 0 | absent | absent |
| Candidate fresh installation (separate install root) | 0 | 2.9.8 | absent |
| Upgrade dry run | 0 | 2.9.7 | absent |
| Upgrade | 0 | 2.9.8 | exact old bytes |
| Bad SHA-256 | 1 | unchanged 2.9.8 | exact old bytes |
| Incorrect explicit version with valid checksum | 1 | unchanged 2.9.8 | exact old bytes |
| Missing release asset with checksum | 1 | unchanged 2.9.8 | exact old bytes |
| Missing SHA256SUMS.txt with release asset | 1 | unchanged 2.9.8 | exact old bytes |
| Rollback dry run | 0 | unchanged 2.9.8 | exact old bytes |
| Rollback | 0 | 2.9.7 | exact old bytes |
| Re-upgrade | 0 | 2.9.8 | exact old bytes |

13/13 expected outcomes (9 positive, 4 intended RC1); per-stage outcomes, output hashes and active/backup identities in external durable matrix SHA-256 B7116866A0501F78D91AAF2F43A826A2119CF563246BD02D23F9BFBA9E56FDAF. No unsupported public asset or package availability assertion. Linux native source-build/package counterpart is independently assigned; final T009 must rerun exact immutable candidate platform and package validation. No native final receipt, review ledger or publication authorization is inferred from these author-side checks.

Exact executed package runner source SHA-256 A55EAE81A9D6DEA78B28C01DFABD256EE2AAF28FE3C160233DB1B7ADFEA64C22. Windows cargo test --locked --offline --test bootstrap_lifecycle: 14/14 PASS, 0 failed/ignored/filtered, RC0, 18.03s execution, raw SHA-256 519600E93EF2EA5CF7E9E921F1239B1AC3203224D6C49488B602B3731EF14BCA. This covers concurrent installs, smoke timeout, invalid input, cross-target dry-run, failed publication preservation and rollback in addition to the real-binary package matrix.

## Linux stage packaging (source-built; not a published asset)

Exact version tree `9bf520248536d8aeaaff0e6505afb40d3d5304f7`, integration commit `464f988aa50231808fee41cbdea91ca0a4f8911f`, and peeled published v2.9.7 commit `6e0523afe25e037a76e74c4488ae7110a3fdc35f` were built in separate clean source clones with pinned Rust/Cargo 1.100.0, locked/offline release builds RC0. Actual version outputs were 2.9.8 (candidate) and 2.9.7 (historical). Locked metadata: package 2.9.8, `rust-version=1.75`, zero dependencies. The historical Linux executable was built from the exact published source, not downloaded as a release asset. SHA-256: historical local `fc2ecc88d3a7f87008e1c42658ab3c9b6ef46ce91ba5651512eb99ba374c5704`; candidate local `3d9455c8c038a7ae203399e236a8e20c9a0841112e29192e98f0a7065a7d0e2a`.

Native `bootstrap_lifecycle`: 15/15 PASS, no skip. Local Bash bootstrap matrix: 18/18 expected outcomes, 14 positive (including candidate fresh/dry-run/version, old fresh, upgrade, rollback, re-upgrade) and 4 expected RC1 negatives (incorrect checksum, absent checksum entry, version mismatch with valid checksum, missing binary). Every negative preserved active and backup bytes/modes and unrelated fixture file; dry runs had no effects. Explicit local release/install dirs and isolated HOME/tmp, no global installation. Both source clones remained clean.

Archive SHA-256 `9f9be83abefeb336adfeec999f4e5d24acf3774077c46da6676cf75e38aa3383`; report SHA-256 `64a7e437da9c0c8cb5f8a0a3be2b84fdf11212563ecee705a2aee0c2ec16436b`. Independent reviewer authenticated 52/52 outer manifest hashes, nested historical manifest, actual binary and fixture checksums, exact version/tag/source identity and all 18 outcome logs. Windows and Linux stage packaging accepted; final immutable T009 reruns remain mandatory. Published install pins stay v2.9.7, no v2.9.8 publish/tag/release.
