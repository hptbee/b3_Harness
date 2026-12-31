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

## v14 F11/F13 defensive managed publication

The existing status and legacy denial are unchanged. Native verification now validates the exact receipt/log reservation set acquired by that invocation, plus the optional execution reservation, under existing namespace coordination before managed publication, proof invalidation, explicit raw-results pre-clear and rollback. Missing, malformed or replaced identity denies the old verifier without changing the new evidence. Ordinary ownership/attempt checks, lock order and unmanaged flow remain. Existing Drop exact-token behavior is not promoted to a concurrent-recovery transaction.

Two actual library tests passed on Windows (2/2, zero failures/ignored, 249 filtered, 1.58s, compile 2.53s): exact cohort negative/positive; native late-publication disposable fixture with an executed benign command and controlled identity change verifies the replacement receipt, log and token remain intact. The first integrated fixture attempt lacked its isolated evidence parent; corrected fixture, not a relaxed assertion. Independent security source and test review ACCEPT for this narrow defensive scope. No claim of transactional recovery or process-wide fencing: direct child/raw-output writes and legacy binaries are not constrained by this new guard absent custody. No durable affirmative terminal-custody record exists yet; new-generation mutation and actual legacy recovery remain incomplete.

## v14 F15 explicit obligation: first full integration execution

Actual test inventory listed both required integration binaries and confirmed all six named cases (the status case, both F14 namespace cases, both active-claim cases, and existing verification interruption/reuse control). List RC0, SHA256 F00B76D7EFE84D4546E70176ECB2798AAD78168CD8B6444C39E517479FEB5EB5.

Actual command cargo test --offline --locked --test run_intelligence --test guard_security_and_behavior, RC101; elapsed 591.117s. guard_security_and_behavior 75/75 PASS (111.46s); run_intelligence 191/193 PASS, two FAIL, no ignored/filtered (479.56s). Raw log SHA256 1254743083B935C3FB8C62EF2E34312EC6055C2C6596F29C727B124EC164E877. Both binaries fully ran; first failure retained. This was isolated independent execution, not the canonical T018 full receipt.

Confirmed failures: pr104r4_sec_dispatch_context_fail_closed_and_approach_id_guard rejected invalid UTF-8 progress as required but with STATE_OWNERSHIP diagnostic missing the expected DISPATCH_FAIL context; s40_f10_precommit_receipt_ancestor_contract_and_exact_commit_boundary attempted to create a side-branch receipt while the run's saved owner branch was main, correctly denied by the later Worktree Reuse ownership guard. Preserve both original behavioral assertions, correct diagnostic/fixture construction at the actual cause, no relaxation of ownership, freshness or receipt consumers. Corrected execution and formal acceptance must be reported separately from this historical failure.

### Targeted remediation of the two actual integration failures

The dispatch caller now retains its DISPATCH_FAIL context for an existing STATE_OWNERSHIP error, preserving the exact detail, exit code and underlying check under the same native locks. S40 now creates its legitimate non-ancestor receipt before binding the legacy fixture's main-branch checkpoint; the later side-branch attempt is explicitly denied with the exact branch mismatch and unchanged prior receipt bytes. The original ancestry, stale consumer, resume and future-descendant controls remain intact. Independent reviewer ACCEPT, no weakened ownership, fixture or ancestry assertion.

Actual corrected targeted execution: pr104r4_sec_dispatch_context_fail_closed_and_approach_id_guard 1/1 PASS, RC0, 5.01s; s40_f10_precommit_receipt_ancestor_contract_and_exact_commit_boundary 1/1 PASS, RC0, 41.85s; v2910_worktree_lifecycle_legacy_branch_and_cross_namespace_owner_denial 1/1 PASS, RC0, 6.06s. Each 192 filtered, zero failures/ignored. These are remediation witnesses, not a new complete integration suite. The earlier 191/193 is retained as historical; exact corrected integration results go in the PR after freezing this commit.

## Corrected frozen v14 candidate and material v15 fixture repair

Exact committed 048a0551ec5ce2257c15180fb4a17d132382bb0f, tree 54cb64e03f61a501b3c286a5b2d2bf01e361a739. Corrected F15 dual integration command RC0, 638.422s: guard_security_and_behavior 75/75 PASS (119.32s), run_intelligence 193/193 PASS (518.12s), zero ignored/filtered/fail. All prior failing cases, both F14 namespace witnesses and F10 status appeared and passed. Raw log SHA256 3EE3561C466053ED6F9A8B49A9CEA29DE37F752EB8EB26B6155BD3D21F8CD84E. This is exact dual-binary evidence at the named v14 candidate, not T018.

The distinct library obligation on the same candidate executed all 251 tests: 250 PASS, 1 FAIL, zero ignored/filtered, RC101, 116.47s tests / 121.876s wall, raw SHA256 894576A628A35B1342FCB5C1B6F87C7456E6335AF085017B686F02140490358E. Both F11/F13 native reservation witnesses PASS. First library failure is the cache fixture's fixed-name temporary linked worktree path already existing, Git RC128, not a confirmed product behavior defect. Preserve the existing host directory and raw failure; isolate future fixture paths with the existing unique temporary guard, no host cleanup. Master Plan v15 adds this test-only scope and retains the mandatory library gate. Exact v15 library revalidation is pending; v14 dual results remain bound to their actual revision.

Targeted v15 cache fixture GREEN: exact library selector 1/1 PASS, RC0, zero failures/ignored, 250 filtered, 15.94s (compile 2.43s). Use exclusively created unique temporary parent and owned child; original shared host directory remains untouched. Source change is inside cfg(test) only, original worktree mismatch assertion and cleanup of its own fixture retained. Independent reviewer ACCEPT. Full affected library rerun on the next frozen commit remains mandatory.
