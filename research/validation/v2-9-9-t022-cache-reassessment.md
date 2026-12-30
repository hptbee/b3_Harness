# v2.9.9 T022 - Historical cache reassessment

**Disposition: KEEP existing independent observations and scoped reuse; REJECT historical T005 as-is; DEFER historical T004.** No production or test change. Integrated baseline `c7ffaca4e9ed6918047f3b0f777cee9edc5a2d0d`, tree `9ef321661dcf49f37d903de12e72acca2df3dd53`, Master Plan v5, T011/T012 integrated. Preserve [Decision 028](../decisions/decision-028-v2-9-5-research-closure-and-deferred-optimizations.md), [v2.9.6 T010](v2-9-6-cache-evidence.md) and [PR #137](https://github.com/hptbee/b3_Harness/pull/137). The historical correctness gate takes precedence over timing/optimization acceptance. There is no proposed new production cache.

## AC1 - new actual replay of the documented historical counterexample

Historical public source `12ae0bb36ed4f97e1ce02b98a62f0104c5eed4ba`, tree `653a006a11eeecf3c3ecc715b904ceabd60b5762`, fetched independently by exact commit. `src/guard/cache.rs` Git blob `9ead2d8dd3da0486fb558c68df1e5c63c98df5e2`, LF SHA-256 `73a3cef5ee7ff100fb00cf01ea107c38dd7ea7ec947d67733c21ef7e048c68cc`; converting LF to CRLF yields `840fcbf09997d4fcec31e57f245bdb4f7849d7ed5efb740314941fef45172b26`, exactly the baseline reported in v2.9.6 T010. This authenticates historical source, not the old instrumented binaries or experimental patch. The previously observed local Windows A/B artifact hashes matched the original report before the Windows device became unavailable; those artifacts could not be executed on cloud and remain **NOT_REPLAYED** in this campaign. The following is a newly built, distinct Linux reproduction of the documented observation counterexample, not a claimed repeat of the original Windows binaries, patch bytes or timings.

Both disposable experimental source arms begin at the exact historical commit. A changes only `verify.rs` with an identical bounded fault seam at `get_tree_fingerprint`; B applies the same seam and a minimal candidate same-scope substitution in `cache.rs`. In standalone check with no precomputed maps and equal nonempty normalized anchor/scope, B substitutes the first observed value for the second. In record with equal nonempty scope, B copies the anchor value. This is a deliberately unsafe experimental candidate for testing the proposed equivalence, not production code or a reconstruction claimed byte-identical to the old patch. The seam is restricted to explicitly designated canonical synthetic fixture root, `src/a.txt`, and live (non-target-commit) observation. It traces call ordinal; its two separate fault modes either return an explicit simulated error on observation 2, or write only the benign synthetic fixture after observation 1 returns. Null mode has no mutation. No real repository/state/receipt/ledger mutation. All fixtures have independently created identical deterministic HEAD `250d56dff1b01a1e2ad81203d5ca73043172c519`, unique state and private config. The original historical checkout remains clean.

| Arm | Patch SHA-256 | Native binary SHA-256 |
| --- | --- | --- |
| A: preserved independent observations + seam | `b97140521ca211dc02a78088edad086c590864fbdad454ddfac9103981080201` | `6911ee10f4bb3419110c1a528728937c9197187a25c60dd55b53305ab8a0c6b6` |
| B: equal-scope substitution + same seam | `0e5964c18264c04d171fbab51fcf3500df2c7594de7d33a9bde9550334f1b088` | `f916ad565e54542704302efb99bf021e192db71aee17d7d249b2d6f8c12218db` |

Actual two serial private builds, Linux x86_64, Rust 1.100.0 (`0ef1bc386`) and Cargo 1.100.0; `cargo +1.100.0 build --offline --locked --bin b3`, maximum two build jobs, incremental disabled, independent targets, both RC0 (54.02 s and 51.60 s, build provenance only). Executed 12 native `guard context-cache --action check|record` controls (six per arm; one synthetic command per arm/setup records the baseline). Every expected outcome was observed; A performs two acquisitions, B one, confirmed by actual ordinal trace rather than inferred from elapsed time.

| Mode/action | A: independent observations | B: substitute first observation | Equivalence |
| --- | --- | --- | --- |
| Null/check | RC0 `CONTEXT_FRESH` | RC0 `CONTEXT_FRESH` | same |
| Null/record | RC0 `CONTEXT_RECORDED`, two equal hashes | RC0 `CONTEXT_RECORDED`, same hashes | same |
| Second-error/check | RC1 exact injected acquisition error | RC0 `CONTEXT_FRESH` | failed |
| Second-error/record | RC1 exact injected error; new cache absent | RC0 published cache | failed |
| After-first-drift/check | RC2 `CONTEXT_STALE`, `scope_changed` | RC0 `CONTEXT_FRESH` despite changed content | failed |
| After-first-drift/record | RC0 **distinct** observed anchor/scope hashes | RC0 two copies of old anchor | failed |

Both arms actual changed synthetic content only in the drift mode. Check never mutates baseline cache bytes; record starts with absent destination, and A does not publish on simulated second-acquisition failure. Clean observed hash `e7b639ef0c785d0fcd22767513598963fd1f26ee` is common to both null arms; actual A drift-record scope hash `8100086ce1cb3e34b087eb6b338cc10794b92691` differs, B writes two old values. The deterministic counterexample reproduces the semantic failure in PR #137 on Linux. It is not a claim of a natural production race, actual Git subprocess failure, or Windows execution on cloud. No timing optimization accepted; correctness failure makes further cold/warm benchmarking of this candidate unnecessary. Historical measured stable timings and their limits remain in Decision 028; no new system throughput, token or cost claim.

## AC2 - current native contract and configuration boundaries

Actual current cache controls ran independently on Linux at `6aa7078dd5f93e10559f1d9e9454c71193a3fcd8` (after T011) and again on current integrated `c7ffaca4e9ed6918047f3b0f777cee9edc5a2d0d` (after T012), never against historical or instrumented production authority. The first pinned shared build SHA-256 `4bdc0c48ad3be8c900e458c3d8e5661fff080175f499d018e8a143899bd83184`, current recovered T012 production binary SHA-256 `b80f4440aa4734e12eb095c2af1dda5c6b0a13371a2d38d93f60b9a3da728903`. Current binary compiled from exact T012 source/test pre-report tree `d922a06901f2b94b5c356172ec1e80f4ac269589`, whose production/test bytes match the recovered `172b2c305cba9bf5b688605825cc86f10f632839`; recovered and current integrated full tree both `9ef321661dcf49f37d903de12e72acca2df3dd53`. Pinned Rust/Cargo 1.100.0 Linux, no duplicate build. B3 version is still 2.9.8 during this development campaign until version preparation.

Each current run executed 29 bounded native/Git commands in independently created disposable synthetic repositories/private B3 state, including 14 actual cache calls. Both 14/14 expected outcomes agree; current matrix:

| Case | Actual result |
| --- | --- |
| Same nonempty anchor/scope record, fresh check, restore exact watched bytes | RC0 `CONTEXT_RECORDED` / `CONTEXT_FRESH` / `CONTEXT_FRESH` |
| Watched file changes | RC2 `CONTEXT_STALE` with `anchor_changed,scope_changed` |
| Caller requests broader scope | RC2 `scope_paths_mismatch` |
| Summary ref removed / cache ref removed | RC1 `CONTEXT_CORRUPT` / `CONTEXT_MISSING` |
| Separate synthetic anchor hash mismatch / scope hash mismatch | each RC2, exact respective reason `anchor_changed` / `scope_changed` |
| Root instructions changed | RC2 `instructions_changed` |
| Git `core.ignorecase=false`, case-different ignore path | actual Git bool RC0 false; native RC0 `CONTEXT_FRESH` |
| Git `core.ignorecase=true`, same request | actual Git bool RC0 true; native RC1 `CONTEXT_ERROR: invalid ignore path` |
| Git `core.ignorecase` unset, same request | actual Git bool RC1; native RC0 `CONTEXT_FRESH` on Linux |
| Git `core.ignorecase` malformed, same request | actual Git bool RC128; native RC1 `CONTEXT_ERROR: invalid HEAD` |

The malformed case fails earlier in native Git HEAD resolution; do **not** infer that the platform fallback branch was dynamically reached. The valid false/true outcomes prove that mutable authoritative configuration changes path-overlap eligibility. Separate stored-field mismatch controls discriminate both obligations without treating the stored artifact as current proof. Missing/watched/scope/instruction controls fail closed. The actual current source still separately reads the anchor/scope in `cache.rs` (check and record), and `get_tree_fingerprint` acquires current maps in `verify.rs` rather than owning an immutable joint observation across acquisitions. Existing explicit reuse-map path retains restricted scope coverage; it is a different contract, not authorization to copy an observation across independently defined standalone acquisition boundaries. Diff from 6aa7078 to current affects verification receipt/proof logic, not `cache.rs` or `git.rs`. T011/T012 improvements do not establish a new immutable snapshot owner or change historical cache authority.

## Decision against Decision 028 obligations

| Obligation | Disposition |
| --- | --- |
| Snapshot ownership | NOT ESTABLISHED across standalone acquisitions; equality of requested paths is not equality of observed state. |
| Observation equivalence | REJECT same-scope substitution: actual deterministic drift produces stale vs false fresh and distinct vs duplicated persisted hashes. |
| Error/diagnostic ordering | REJECT substitution: simulated second error and no-publication behavior disappear. |
| Coverage equivalence | Exact scoped baseline/current controls retain independent path/hash checks; existing explicit coverage rules KEEP. No broader-scope reuse authorized. |
| Independent evidence/freshness | KEEP existing independent checks; a cached input or text hash does not prove current verification, review or ledger acceptance. |
| Existing explicit fingerprint maps | KEEP under existing native bounded map ownership/coverage. New standalone reuse not justified. |

Historical T004: `git.rs::test_repo_case_insensitive` returns a bool, collapsing missing, malformed or failed observation into a platform fallback if reached. `cache.rs` resolves configuration at caller validation, recording and candidate-specific checking. Current actual true/false path-eligibility difference and malformed fail-closed path reinforce the reason not to memoize across mutable or transient authorities. The original later-hit/all-stale synthetic gains do not establish representative common-path or P95 improvement, authoritative/fallback identity, or an immutable invocation policy. DEFER T004; no generic cache or repeated query suppression. Original T005 candidate REJECT AS-IS; future work requires an independently reviewed explicit observation owner which satisfies all six obligations, then measured matched cold/warm controls with unchanged evidence. This task adds only the validation report.

## Evidence and limits

Durable synthetic evidence archived outside repo with manifests rehashed before archive; no raw product files, private external source, user secrets or absolute local paths in tracked report.

- Historical new Linux reproduction: archive SHA-256 `a8f607e9faf6c11cdece41155aad6cb08b494391788db45f295960ece5a38488`; 97 manifest entries SHA-256 `f889b18c74230d2f02ffbd7a19a88fe1c761641cf4f9e381bcbe65aacadaa4c9`. Includes exact public source identity, both patch files, build/toolchain/binary identities, raw native commands, outputs, return codes, observation trace, synthetic artifact fields and executable driver. Driver RC0 12/12 expected controls; no post-failure production implementation.
- Initial current Linux baseline 6aa7078: archive SHA-256 `8571521a4c6c0d87a87a5383f5519d871c06804cf3809f4582f6a1e7c8750e4d`; 65 manifest entries SHA-256 `f4de75f541c7cfcc488e195f3e78e66c856c8649d1b6378e5c7440faf6306f88`.
- Current exact integrated c7ffaca4: archive SHA-256 `f4e96eeda50b4364482b0fe0e7a0757c9504c9723b3028900c808ae198035c80`; 69 manifest entries SHA-256 `ea7c966239ea3a4b76602c5106f761f831a134cd68bba08f833c573ae9a3c30e`. Both current control drivers RC0; actual native 14/14 expected outcomes each, including deliberately failed/stale controls.

The original Windows historical A/B executable replay remains unavailable while the Windows host is offline. The new exact-public-source Linux counterexample is sufficient evidence to reject the proposed equivalence, not to turn the unavailable exact Windows replay into PASS or claim production performance improvement. No CI enablement, release, governance waiver, source/config changes or new dependencies. Future candidate eligibility remains blocked on the actual observation contract rather than time saved.
