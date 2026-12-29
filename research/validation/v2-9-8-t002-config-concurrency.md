# v2.9.8 T002 — configuration write transactions

## Disposition

F01 confirmed in an isolated Windows fixture. Configuration setters previously read and edited a snapshot before atomic publication; atomic publication alone does not serialize the complete read–validate–modify–write operation. Two simultaneous successful setters can publish different snapshots and lose a distinct key. Optional adapter initialization and explicit config initialization are sibling writers. Personal and project sizing checks also read one another's effective configuration, so locking only the destination cannot preserve that invariant.

The implementation serializes cooperating native writers using an exclusive, canonical directory-scoped lock, acquired before reading configuration and released after publication. Same-directory aliases share a lock; multiple directories are acquired in canonical order. Personal/project setters cover the applicable validation-layer dependency; dry-run remains read-only. Force and non-force initialization and optional adapter initialization use the same native transaction boundary. Existing non-overwrite, comment preservation, semantic validation, tracked project configuration restrictions, LF normalization and reparse rejection remain in force. A bounded busy diagnostic is explicit instead of silently losing a successful update. Token ownership prevents ordinary guard cleanup from removing a replaced marker. No Cargo dependency, schema or context change is introduced.

An abandoned marker is deliberately not automatically reclaimed: a user must first establish that no writer remains and inspect the target before conducting recovery. A killed non-force initializer can leave an incomplete newly-created file and a marker; no claim of automatic crash recovery or transactional cooperation with external editors, older executables or privileged arbitrary path mutation is made. Same-directory custom files conservatively serialize; no throughput improvement is asserted. Existing readers are unchanged.

## Separate AC4: implicit run context

An independent historical route-control witness confirmed that an empty nearest .git marker could satisfy an implicit --run-id/--namespace lookup even though the actual Git topology was invalid. Implicit matched run-context routing now checks the selected pure-filesystem Git topology, including the common directory, before accepting it. Malformed nearest markers fail closed rather than skipping to an enclosing valid checkout. Explicit --repo-root (including non-Git roots), explicit --inherit, ordinary config routing and local .b3 layer discovery remain available. Integrated F02 bare/linked topology parity requires final candidate validation.

## Native evidence

Worker baseline: plan commit 8814a1d2c522def86b27426968107eb774476189; historical published Windows v2.9.7 executable SHA-256 aba06e1a3209d84f1dbaa0bd11c17c5f6f6c170550eeea7bdb883bd545725102. Disposable fixtures only; no owner's configuration modified. Historical actual process pairs: 20 distinct-key concurrent pairs, 40 successful exit codes, 2 lost updates; sequential control retained both keys. Comment-rich seed 96,410 bytes. Raw baseline JSON SHA-256 E6A4D93F7E546C12FE5CC6CBBD630DBDC765830E6E52F4574A543FE36B1DADEC.

Pinned Windows Rust 1.100 baseline, exact newly-added tests against unmodified baseline production:

| Selector | Exit | Raw SHA-256 |
| --- | --- | --- |
| v298_f01_config_write_lock_busy_dry_run_and_recovery | 101 | 8DC3703760014E048A1BD85C9137E45FD443233E0AE717CFA2E0D58D9BD47042 |
| v298_f01_optional_adapter_init_obeys_config_transaction_lock | 101 | 0E20E79C38D476DFF6901B7FEA3AC33A83C8826996DF0AF6A0DC56583FE5F324 |
| v298_config_implicit_run_context_requires_verified_git_topology | 101 | CA8C42385E43FD12E21599340986261BECF2FFFC1786ACC64BB885C1FF6B7028 |

Candidate Windows Rust 1.100 offline locked commands (isolated HOME/USERPROFILE, explicit disposable Git author, external Cargo target, 3 test threads):

| Command/selectors | Exit / passed | Raw SHA-256 |
| --- | --- | --- |
| cargo +1.100.0 test --offline --locked --test config_and_routing -- --test-threads=3 | 0 / 30 | 1F68BD376EB329C864ABFB2F3A50EA844DC84F15C86A460EBE554D6E6E601BDD |
| cargo +1.100.0 test --offline --locked --lib config::tests -- --test-threads=3 | 0 / 5 | 95B0ADB182CB7C21A43EE7B9AC1D82A6CA89FB5B9486D5550B86D75D5D2368B5 |
| cargo +1.100.0 test --offline --locked --test adapters_and_hosts v298_f01_optional_adapter_init_obeys_config_transaction_lock | 0 / 1 | F20F35619FAE7880639350F58454A19C31C282DA0066DF8A46668EA8306D8840 |
| cargo +1.100.0 test --offline --locked --test adapters_and_hosts config_personal_and_skip_config_init_lifecycle | 0 / 1 | FF8061252B2D7308F1E3B1D14ECEA49449F6A676F04A903AF1BC0FD3FE18DFD7 |
| cargo +1.100.0 clippy --offline --locked --all-targets -- -D warnings | 0 | 6D3A73E23C5A59F0F215B737C443AD64756A48806874CC10BF021702C07A08DE |
| cargo +1.75.0 check --offline --locked --all-targets | 0 | CB4A6F87B043487C9CAD65F8F8A9529A0DA15B62C341D3383575ABA34B9C1340 |

Formatting passed. The 30 tests include actual barrier-started distinct/same-key and layered-conflict processes, held-marker negative, recovery, dry-run, init race, explicit/implicit route controls and existing regressions; mixed-layer semantic conflicts allow exactly one successful writer. Unit ownership witness directly replaces a disposable marker and verifies old guard drop preserves its bytes; same-directory alias dedup and empty-created-directory removal are exercised. Adapter busy remains nonfatal but creates no config; recovery after release initializes normally. Another actual candidate CLI probe used 40 concurrent pairs (80 successful exit codes, zero lost keys, all comments preserved, no leftover lock), SHA-256 1BD885EB14317AD6C0EF5EE3574A911AF8F632A797B8AADE6DCAC3EDB153ACD5. This is a descriptive correctness witness, not a timing comparison.

Historical candidate failures are retained: Windows canonical verbatim path handling (17 failures; SHA-256 8FB9AF3DC6C5DFE72064C6F904DE47D800A36E5D603081636E91F7538D9F4C2A); isolated fixture Git identity and unsupported same-key value (5 failures; SHA-256 9B25FF7DC267A5C35B333B045FFA1928C35B85E7A8DF3712CD5672173D94C5B7); redundant-borrow Clippy findings (SHA-256 660471D502F4686025C7F2318ECB43C1F9C53010DC3F597225C3D0CEBA34B749). These were corrected before the successful focused rerun. MSRV reported an existing unrelated test helper warning, not a compile failure. Final subsequent source adjustment restricts Windows-specific canonical string normalization to Windows; Unix retains the native PathBuf without lossy conversion. Windows behavior is identical, but the earlier worker logs are not fresh evidence for the final Git identity.

Linux/macOS native filesystem behavior and integrated exact-candidate freshness remain to be validated by the Parent. These worker results are not formal independent approval or final release readiness.

## Independent review correction: nested directory ownership

Independent review found that the first T002 implementation used untracked recursive creation when a lock parent had several missing components. A personal set with a nonexistent nested project root could leave an unrelated directory tree; project set with an absent nested personal home had the same ownership problem. Original production baseline passed the disposable exact selector (RC0, SHA-256 6D061189206DA80BD3900EE1213606E825468EF12797F59E8B906A9BCBB171A9); first T002 candidate failed on the leaked missing project tree (RC101, SHA-256 BCA8175AB31B9D1930E42BEED05EF7E1E26674F8991217FE4B05BEAF6172C6B3).

Track individual successful directory creations in one transaction-wide guard, so cleanup runs reverse-order after all locks have been dropped, including on partial construction failure. Do not claim existing directories or another writer's creation. Only nonrecursive empty-directory removal is attempted. A populated directory, or a directory currently used by another operation, is deliberately left alone; concurrent outsiders may prevent cleanup and no arbitrary deletion or automatic recovery is promised. Canonical lock sorting and deduplication remain unchanged.

The strengthened CLI selector exercises both directions, successful set, validly parsed but semantically rejected sizing change (exact unchanged bytes and sizing diagnostic), and absence of all validation-only ancestors. Original baseline also passes this strengthened selector (RC0 SHA-256 FE18E9990092E9B74E1A982A284D276E4ACC33CFED8010E8F0997466C9712447). The unit witness additionally tests overlapping ancestor/descendant lock paths, partial setup failure and actual populated content retention.

First cleanup candidate full configuration 31/31 (SHA-256 6A37DAFA7F84EBEB30872C3550FF0748C09B94D1D7C7D747FC2B68F6F5218058); library config 5/5 (29961B8D72411B77D57C955934E73E495DF05F1E260BE1051B396DFAB476C2ED); adapter lock 1/1 (01789C61F7CE61F2EF2FC70EE719CAD97B7E6DA442DE94AE0C4DFCB4E1DF5AEE); all-target Clippy RC0 (DF83711146CDE98764A3432C50DA4D27BA58468DAA3B43F53C1FC73F60487E61). These results supersede the earlier worker candidate only for this local focused scope; final integrated verification remains required.

Strengthened semantic-control full rerun: config 31/31, adapter lifecycle 1/1, MSRV 1.75 all-target check RC0 (existing test helper warning), cargo fmt --all -- --check RC0. Raw SHA-256 identities: nested-cleanup-semantic-full-green.log FA3A3C1D5397EE2AFAB0B895573EAB55A6A2E26A8267B92EB17646E157949871; nested-cleanup-adapter-lifecycle.log C4150D879B6CA0E878383FDC4C704D82B6D929BE8D3E998B677043E3770A499A; nested-cleanup-msrv.log B905B7C1CF59E0ABDAA2D3F6EDFD564476BC8A9C23AFE1EE50236C7C5AD5FBD3.
