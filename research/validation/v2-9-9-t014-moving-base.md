# T014 — Moving-base assessment

**Author result: KEEP same-base fail-closed boundary; DEFER cross-base transfer.** T007/T013 integrated; this report is assessment-only and awaits independent review. No actual campaign ledger mutation.

Historical provisional authority (not current evidence) 6aa7078dd5f93e10559f1d9e9454c71193a3fcd8/tree d4be3af15a693af80c6604f7c4e72bf25e32aed3, actual pinned Linux Rust/Cargo1.100 authority binary SHA256 4bdc0c48ad3be8c900e458c3d8e5661fff080175f499d018e8a143899bd83184. Disposable Git repository, no actual campaign ledger. Native script RC0, 44 driver commands (Git29 RC0; native10 RC0/1 expected RC1/4 expected RC2). Log SHA256 d969214064b796c829241edd5d6dfba3bb70cb13fa76d4b66bfd2337d743f0fa. Archive SHA256 35f05ba94b1ee1d2b74c04227aff83febc2ef122d1d4949369fcd408675b8a3a, 9/9 manifest verified, Library libfile_9b6922d0561c819184b20e4f37f7c81f.

Original XS one intended path/unit. Direct compare using advanced trunk introduces its base-only docs path (two paths/two units); isolated clean merge preview against authoritative new base correctly yields one intended file/unit. Comparing that preview against historical base also yields two, so one must not choose whichever apparently provides capacity headroom. Native reconcile to new base both before/after preview and to divergent alternate base RC2 incompatible base/target; original ledger 1/5 retained byte-identically SHA256 6ddaabfa01712503e6d2e4a1fc5999572e6f7def2ad9103c13c8b3745d979738. Old full receipt RC2 stale, target-aware merge-policy RC1 ledger_target_mismatch.

This demonstrates moving-base behavior is separate from supported same-base descendant continuity. Preserve fail-closed lineages, authoritative merge preview and actual effective inventory, never reinterpret base drift as material growth. Defer cross-base review transfer/migration/retarget; no native change justified. No real charges were altered.

## Exact post-T013 validation

Current commit `5826cb8531e2ed6bc2a2db16991367ef5aa8aac9`, tree `6fd13dbf167671e21e30f61ea803a6596276ebfe`, clean. Native executable and compiled integration-test executable from exact `c7ffaca4e9ed6918047f3b0f777cee9edc5a2d0d` (tree `9ef321661dcf49f37d903de12e72acca2df3dd53`); the only intervening path is T013 evidence Markdown. Production and test sources are byte-identical. Linux x86_64 Rust/Cargo1.100.0, native SHA256 `69496d8001f5fa776069ce1c54176c34500039f60572e7027a6983feb4656c43`, integration test SHA256 `6e442ad3c8009f2dba8dceffa79d1875d52b213ef01596f6eff674d5b7d134a4`.

Current standalone disposable native characterization RC0, 44 driver commands (Git29 RC0; native10 RC0/1 expected RC1/4 expected RC2), raw SHA256 `ea85fde3124f6df185e123c6a81aa8e4862dfd975cb5fd770333b90d8bbcc902`. Actual historical base `23a3f255a220c43a27ead2b0f6d22a95cee5ca26`, advanced base `7e31027259840c03194cd16137dfc067bc20a5f3`, original candidate `8d26b2236c8d672a15066dbde6348d46513afd18`, clean preview `d6bda7e79c6e12de47386bd8c203e970ca2a4b48` tree `7d3fac7f9960df88fe00b843015b76ee7c18e468`, divergent base `e5463f1fa75d2e0f8ea73bf4d338adec650435bd`.

| Current native observation | Result |
|---|---|
| Original same-base inventory | XS/LOW 1 unit, intended feature only |
| Direct advanced-base comparison without preview | XS/LOW 2 units, includes base-only docs |
| Clean preview against its actual current merge base | XS/LOW 1 unit, intended feature only |
| Preview compared against historical base | XS/LOW 2 units, includes base-only docs |
| Reconcile to advanced base before/after merge preview, divergent base | RC2 `LEDGER_STALE: incompatible reconciliation base or target`, no mutation |
| Old full receipt after preview | RC2 `VERIFY_STALE` |
| Native target-aware merge policy | RC1 `MERGE_BLOCKED: ledger_target_mismatch` |

Historical and live disposable ledger SHA256 both `61da700e02dc3526f707c7accc8fcefd7733791be6172da2dee5bcaa36b3a081`. Native charges remain one of five, original pass log `pass|1|U01|unit:REVIEWED|1`. Not an actual independent reviewer effort count.

Exact planned existing integration selector `v245_review_target_and_snapshot_identity_a01_to_a08` on existing compiled test binary with `--exact ... --test-threads=1`: first direct attempt RC101, 0 pass/1 fail, 74 filtered, 0.38s, because required nested Cargo verifier was unavailable (PATH lacked Cargo; A05 `VERIFY_TOOL_UNAVAILABLE`, exit127). Preserved raw first failure SHA256 `0c6700870cccaa8879bedd9c2d01df6cf8fdfc1c9913486ec8d889aa37fd9eab`. Corrected only pinned PATH/RUSTUP_HOME/CARGO_HOME/RUSTUP_TOOLCHAIN=1.100.0; exact selector RC0 1/1, 0 failed/ignored/measured, 74 filtered, 2.72s, stdout SHA256 `a1e22bf78b2d78223aa9724e48d143366ec2fdaa42c8e5ad2e6e72807cc30110`. No source/test change or additional build; no full-suite claim. A02 asserts authoritative merge-base branch inventory excludes base-only files; A05 receipt/index drift, A06 amend, A07 bad target retained. T013 current 8/8 tests additionally cover stale targets, backward history, partition and blocker behavior; no duplicate run counted.

Durable current evidence archive `libfile_9ec8697424188191ba12d0eb9c476ecd` SHA256 `9380a12de9de00b35d25ca17f1cf71194e83543af3a25e68a921c882dcb857b5`, 16/16 manifest entries verified, includes raw first and corrected attempts, native script/identity and actual disposable ledger/receipt.

## Disposition

The authoritative current-base merge preview must be evaluated separately from historical direct comparisons. Neither direct diff growth nor a fresh preview permits transfer of reconciled same-base evidence to a different base lineage. Current native rejection is correct; no migration, retarget, reset, arbitrary capacity or weakened verification justified. Preserve previous charges and archive, report a genuine blocker if the authoritative campaign base moves. No native production change or formal governance authorization. Independent adjudication pending.
