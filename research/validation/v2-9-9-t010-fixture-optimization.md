# v2.9.9 T010 — Bounded fixture execution and compatibility

**Disposition:** IMPLEMENT narrowly scoped optional developer invocation guidance; DEFER broader fixture/setup changes. Actual 6-thread measured improvement for one selected Windows group only. No source/test assertions changed, no default concurrency or mandatory coverage changes.

## Exact preregistered experiment

The [T004 profile](v2-9-9-t004-test-profile.md) prioritized actual Windows suite hotspots and deferred the insignificant redundant resolve-run optimization (12/12 native path parity, potential ~2.5–3.4 s accumulated over 188 lexical constructor call sites, not measured full-suite saving). Its first existing-binary thread arm was invalid: RC101 (1 pass, 5 failures; all `b3_home_resolution_failed`) because the exact compiled release-proof binary embedded an expired temporary manifest source root. Do not reinterpret that result as a product/parallelism failure or restore the old source. It remains separately documented.

T010 performs the preregistered stable-root matched 2/4/6/6/4/2 warm group on clean detached published baseline `97b3ad1afb6527fdb4062861bf77936067d4a997`, tree `4a8fee5cda84d14f1e3e13ed4e056d3c7dd05f6a`. Actual Windows x64 host (20 logical processors), pinned Rust 1.100.0, MSVC BuildTools, private fresh target, locked/offline, 2 build jobs, incremental off. One cold compile `cargo +1.100.0 test --offline --locked --test run_intelligence --no-run`: RC0, 36.599 s command wall; compile stderr SHA-256 `284C059B07F2E5429F9F9C182EA68F2A490B1DA77325D4608B14359DA640B4AA`. Only one compiled suite executable discovered (5,430,784 bytes), SHA-256 `CDDDA0BDFE62A67AA05F76C59FFB4EC2187EA76797D1801238372B5C190CF18F`; actual fixture debug b3 SHA-256 `F7EFC8DB9B040C674922D5872D1A06879DE68555274FFC0C57AC3439FB2A6431`. Read-only binary inspection confirms both stable embedded manifest source root and actual fixture executable location. Baseline HEAD/tree clean before and after. Source tree not recreated or shared mutable with current candidate.

One actual discovery command `<compiled-run-intelligence> pr104r3 --list` matched exactly the preregistered six identities:

- pr104r3_completed_research_rechecks_declared_inputs_without_approach
- pr104r3_consumed_file_is_a_freshness_input
- pr104r3_pending_row_still_checks_active_dispatch_reads
- pr104r3_progress_table_cannot_expand_dispatch_write_scope
- pr104r3_qualified_owned_bare_filename_stays_freshness_input
- pr104r3_sibling_audit_lifecycle_ownership_and_consumed_inputs

Each execution `<same-compiled-run-intelligence> pr104r3 --test-threads=N`, direct libtest wall (not Cargo compile/launch setup), no extra warmup or repeated full suite, balanced order. Each arm has distinct process-local fresh HOME/USERPROFILE/TEMP/TMP/config roots of identical path length (74), isolated Git fixture identity, no actual user config/ledger/state, and no inherited B3 override; fixture-local repo, state, dispatch and receipts are still allocated by existing RunHarness. Six distinct profile directories; verified neutral base ancestor Git marker count 0. Read-only follow-up inspected seven base-root ancestors in baseline and current profiles, all non-reparse (0 each). No shared mutable roots across arms. Existing common helper uses immutable seeded Git copies and unique PID/sequence fixture identities, unchanged. Same suite binary and stable source throughout; OS caching and background workload not fully controlled, but no other campaign native compile/test admitted during window and observed compiler process counts 0 before/after each arm. Actual system CPU % snapshots before/after are contextual, not in-trial CPU time. Cold compile separate, all per-arm executions reuse warm compatible artifact.

## Matched actual results

| Trial | Threads | Wall s | libtest s | CPU before / after (%) | Actual result | stdout SHA-256 |
| ---: | ---: | ---: | ---: | --- | --- | --- |
| 1 | 2 | 21.714 | 21.69 | 16.09 / 22.28 | RC0; 6/6 | AB1BC8EA94B684E5795076C9AAC214DA853475E60B46459B1B362AC114F9B9FD |
| 2 | 4 | 19.746 | 19.72 | 20.11 / 24.14 | RC0; 6/6 | F15B5674EA2A311A1863DB7C8B8845F3F8B2268D0E49E9730183F284C9AE55BE |
| 3 | 6 | 17.228 | 17.20 | 27.37 / 13.02 | RC0; 6/6 | 827E775321331D04376F4A779E3EB682ABCFDFBD0445734B573F1BA6BDE0F1B0 |
| 4 | 6 | 17.507 | 17.47 | 34.43 / 21.54 | RC0; 6/6 | 0F4E06F69AA29E626CCD11D9C5B2CA4F7C748C13D63EA130FEF37705360D5385 |
| 5 | 4 | 19.435 | 19.41 | 18.82 / 22.48 | RC0; 6/6 | 467F002301AA3D9C3C6140595D6FD130D26AF78EA326E582A49E99CFBB1C8349 |
| 6 | 2 | 21.842 | 21.82 | 24.76 / 18.27 | RC0; 6/6 | B2870004509C69B063AC6E9464F3F8931E14BE8F7F79D16127E9FF1103830BAF |

All 36/36 actual selected executions pass, each exact sorted six-name parity with discovery, 0 failed/ignored/measured, 174 filtered per arm (180 suite names at baseline). Filtered cases are intentionally outside this development group's scope, not claimed verified. All six stderr captures empty SHA-256 `E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855`. Baseline evidence manifest 32 entries SHA-256 `A8AFE0C1DFC7EB034C024666D05316169206AE64518578C2D7C0943C229DD23A`; exact runner script SHA-256 `8B197176E68D552C2509DC195C928A02938825951F85D8BA4A2ECB3F84992A52`. Raw stdout/stderr, per-arm UTC/process CPU snapshots/profile identity/RC/name lists, cold compile evidence, summary, actual tested executable copies and immutable source identity retained durably outside repository.

| Threads | n | Median wall s | Range s | Reduction vs 2 |
| ---: | ---: | ---: | --- | ---: |
| 2 | 2 | 21.778 | 21.714–21.842 | — |
| 4 | 2 | 19.5905 | 19.435–19.746 | 10.04% |
| 6 | 2 | 17.3675 | 17.228–17.507 | 20.25% |

Both six-thread observations are below both four- and two-thread observations. For this particular group/host/conditions, six threads saves ~4.41 s median **warm selected-group wall** (20.25% relative to two). n=2/arm, uncontrolled background/OS cache, no tail inference. Cold compilation may dominate normal development feedback. No extrapolation to other groups, full suite, release wall time, Linux/macOS, actual project workflow, CPU cost, or token savings; user benchmark targets remain unproven globally.

## Current-candidate compatibility (separate identity, not matched timing)

Current integrated source `f85e793cc5ea43ba89f273845135f569c2527b00`, tree `03f08537376a04b7d12583285093d6a8ad795bbe`, clean isolated T010 branch before docs-only change. Different guard implementation and new tests since baseline; no comparison of its absolute timing as source optimization. One distinct cold compile at pinned Rust 1.100, locked/offline/private target and 2 build jobs: same command RC0, 35.846 s wall, stderr SHA-256 `84187453FD32C0ED5ED7C45025B9E49CF85FFAE80239FF962DD56CF0496C0C3B`. Unique 5,453,824-byte suite binary SHA-256 `EC2C1A369B7B9B4ECC528211CD07C49239DE9793DAC6C5D561766D26B1314B49`, actual fixture b3 SHA-256 `0A09E4720F538C7272D53BB9C3E4677250827DDEFE03A4CE943A9C49BB05E7DB`; stable embedded current source root and fixture executable confirmed. Direct complete discovery only: 181 suite names (one added by earlier wave task). Direct selected discovery exact same six. One warm `pr104r3 --test-threads=6` execution, fresh independent neutral profile length74, CPU 19.1/28.62 pre/post, no compiler before or after: RC0, **6/6 PASS**, 0 failed/ignored/measured, 175 intentionally filtered. Elapsed wall 18.108 s (libtest18.09 s); stdout SHA-256 `0E9E87233F21418D18A6D93FB1478842A12627F64AEB08D1C859032D5AAE4DC6`, stderr empty. This proves current scoped compatibility, not a current-candidate 2-vs6 benchmark or a full gate. Exact source remains clean after test. Candidate evidence manifest 20 entries SHA-256 `6BBEA2A8F6E97BCD89B64464B692DA0955E370DF2CF14F31132A50A6F95F41EF`. Initial generated candidate wrapper failed PowerShell parsing before any actual test (author tool transcript, invalid script retained hash DD3EC6402964FC26F334416E5F99D6C8762AC7B645C4D83884C711F2898425B6); corrected source hash DBCDBD89D00166CC4C0C4CEF9744F8FE9D14070A89CC7BD1EDC82CED5E5D4CA6 ran the one actual trial. Raw logs, identity and both scripts durable, no repeated candidate execution.

### Preservation and limits

Inspected the exact selected test source: covers legitimate result acceptance then stale consumed input rejection; active read freshness regardless of pending row; forbidden write-scope expansion; owned bare Makefile prerequisite packet and traversal rejection, stale/committed input; research declared input change invalidation; missing progress row and SHARED_READ_ONLY write inflation rejection, transitive consumer invalidation and unaffected task eligibility. All original positive/negative assertions remain and actually executed in each group. Between baseline and current, selected source and `tests/common/mod.rs` unchanged (current run_intelligence diff adds other tests at end only); no test was edited by T010. Existing earlier platform/ambient Git root and malformed/non-Git controls remain mandatory where applicable; these particular measured arms are verified **neutral** only. Ambient non-neutral root is not in the new guidance's eligibility; no current-candidate alternate-ancestry timing or new ambient test claim. Preserve historical T004 expired embedded-root negative. No mutable state sharing, ignored tests, shortened timeouts, new dependency, global cache or CPU scheduler. No new full suite or historical matrix run. Independent evidence/harm review and later exact-candidate native acceptance remain Parent gates.

## Narrow implementation

Add a contributor-only optional invocation example in [scripts/README.md](../../scripts/README.md#bounded-development-test-concurrency): six pr104r3 identities only, same verified compatible compiled artifact and stable source path, fresh independent neutral fixture profile, no competing builds/tests; discover/compare names and require actual RC0/complete parity. Six threads chosen because both measured trials improve over 2/4. Use the normal configured test concurrency if platform, root, identity, workload, isolation, or prerequisites differ; investigate failures, do not hide them or blindly rerun. No script/preflight/test source changes and no global default. This is actual scoped invocation acceleration for the measured group only; preserve all required L1–L5, mandatory platforms and current receipt/review authority.

Verification: actual baseline 36/36 and current group 6/6 exact parity; source/test bytes unchanged by T010 guidance. Current compile/exec bind exact f85e793 production/test tree, while following docs-only commit does not alter the behavior under test. Report and guidance link/diff checked separately. Every subsequent required acceptance remains exact-candidate, never inherited stale PASS. Rollback guidance/report only, preserve measured evidence. No unsupported full-suite or token/time/cost/quality claim.
