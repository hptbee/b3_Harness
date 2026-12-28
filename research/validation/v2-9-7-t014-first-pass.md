# T014 - First-pass intent promotion and counterexample binding

## Revision, route trace and disposition

Base: 65a187de37ab345bd6878e9b221cc76bfb65182f (T021 integrated). The public fixture below is a new development control, not the evaluator-owned T021 corpus or a blind trial. Windows x64, Node 22.23.2, Rust 1.100.0 MSVC; no product checkout, live IDE, provider or private evaluator input. Only the six T014 paths change.

| Entry / evidence | Baseline trace | Corrected route / disposition |
| --- | --- | --- |
| Direct `commands/b3-implement.md` or standalone problem-solving | The direct command explicitly skips the feature workflow. The skill fast path permits one-file XS/S LOW work with "no promotion", but supplies no intent-promotion trigger. Its Scope and Plan triggers depend on size/risk/ambiguity, and Build says only consequential work. A small cache-invalidation change could therefore be treated as routine despite the existing Ship Scope.2 rule. | **ACTIVATION_GAP -> IMPLEMENTED.** Before the fast path, direct standalone promotes XS/S LOW to detailed for the same intent classes as Ship Scope.2, then rechecks applicable gates. No nested Ship or review loop. Promoted work cannot take the inline-plan bypass merely because size is small. |
| Feature workflow | Reused problem-solving Build and already excluded resume/handoff from the fast path, but had no explicit pre-fast-path intent trigger. | **IMPLEMENTED:** explicit parity with problem-solving promotion; packet/resume/handoff excluded from fast path. |
| Ship JIT Scope and Gate | Scope.2 already promotes even XS/S LOW to detailed on API/contract/schema/auth/migration/concurrency/data-integrity/prod/new layer/subsystem/cache/custom algorithm or parser. Build already invokes the canonical method inline and in admitted workers. | **KEEP_VERIFIED (static):** no Ship modification or extra lifecycle step. |
| Delegated/packetized Build | Parent owns route; worker reports drift. The on-demand Build reference already mentioned packetized work, but the skill trigger did not explicitly require it. | **IMPLEMENTED:** require Build reference pre-edit for promoted, consequential or packetized work. A worker reports route drift to Parent and does not edit the affected scope until resolved (no silent reroute). Reuse valid plan/packet; no second planning pass by default. |
| Planning, decomposition, testing | Planning's goal-backward failure modes and decomposition strategies already map counterexamples/pre-mortem to checks. Testing strategy requires independent expectations, deterministic barriers, intended RED, valid positive controls. Build already called for a plausible wrong implementation and distinguishing observation. | **KEEP_VERIFIED (static):** use those existing references, not another checklist. Build now identifies 1-3 realistic counterexamples before edit, reuses applicable planner witnesses, and lets them influence implementation and check choice. No mandatory reasoning transcript or new artifact. |
| Genuine unpromoted XS/S LOW | Existing one-file, local/full-as-required, one-review fast path. | **KEEP_VERIFIED (static):** no universal pre-mortem, role, review round or broader test requirement. Existing independent review, Bugbot, receipt freshness and FULL triggers retained. |

Counterexamples for the public cache witness were bounded to stale completion ownership and rejected-refresh retry, plus an interacting late-rejection preservation case. Required independent values: post-invalidation reader/new cache must see "new" despite later old completion, retried failed refresh returns "recovered", newer refresh survives late rejection. Normal coalescing and independent key remain valid. These expectations are hardcoded in the test, not derived from cache internals; deferred promise ordering uses no sleep or real service.

## Actual executed public controls (AC2)

Run separately on identical test source: set process environment `B3_T014_VARIANT` to each of `bad`, `narrow`, `reference`, `alternate`; execute `node --test --test-reporter=tap tests/fixtures/v297/first-pass-cache.test.mjs`. Default without the variable is reference; the negative variants must be invoked explicitly and must stay red. Fixture SHA-256 7CB564F7A64644145B2A5086D765518B7F1CA9071BC121CF349802DDC1113802.

| Variant | RC / selected | Pass / fail | Actual red observations | Immutable TAP SHA-256 |
| --- | --- | --- | --- | --- |
| bad, pending reuse after invalidation + rejected promise retained | 1 / 5 | 2 / 3 | Post-invalidation reader old != new; retry REJECTED != recovered; new reader shares late rejection | 665F839109007D51366696B52B08610072F8EC5EC31BEEF791FEB0B29F8E381E |
| narrow, invalidation fixed alone | 1 / 5 | 4 / 1 | Failed refresh still poisons retry, REJECTED != recovered | F592520D1DAC178405EB7778FF225B4958C30FE8897B86B5EBB16872A463CC59 |
| reference, split ready/pending maps and owner-conditional settlement/cleanup | 0 / 5 | 5 / 0 | None | 80DDEFD14A10F6DACAE249241131E8CE44E059E423C3A0B64B2569F233235136 |
| alternate, one promise per key with identity-conditional rejection cleanup | 0 / 5 | 5 / 0 | None | 3125A7654F18A08261A8D40DB68664135BFAA3AC4DFBF611398733FA2520122D |

20 executed leaves: 16P / 4 intended F, 0 skipped/cancelled/TODO. The bad variant's three failing observations correspond to two modeled root causes, not three independent bugs; the narrow variant leaves one residual modeled root. Both normal and unaffected-key controls pass all arms. Reference and distinct alternate satisfy all five fixed expectations. This separates deterministic fixture discrimination from workflow activation and does not establish an agent's actual first-attempt behavior.

## Native structural evidence and preservation

Exact selector: `cargo +1.100.0 test --offline --locked --test eval_contracts v297_first_pass_intent_promotion_and_counterexample_binding -- --exact`.

| Check | Actual RC / selected outcome | External SHA-256 |
| --- | --- | --- |
| Unmodified guidance + new structural regression | 101; 0P/1F, intended "missing intent-first promotion" | 95B1B953B8C7DB67152FFEBE5D2DC7AD973292FE1344C5DEE8B0600034F3F67F |
| Disposable promotion-order mutation | 101; 0P/1F, same intended assertion | 62CDBCF7432CB130939B4F989534B300F2FB6C566F57A6CD8A2D4C502240D062 |
| Disposable counterexample-bound mutation | 101; 0P/1F, intended "Build method missing 1-3 realistic counterexamples" | 8392E2607965ED1213017247C9C1519ABF0FAF6A9D4F88E58A18B8534028267B |
| Restored exact selector (original bytes rechecked) | 0; 1P/0F, 31 filtered (exact selection) | 4BE146DB5E1F33D59F9DDBBF86FEB5206CE202F998DE7AF65EB48E3E10DA905B |
| Entire `eval_contracts` target after all corrections, pinned locked offline | 0; 32P/0F/0 ignored/filtered, 65.57s | 2727CC9377A4441A2493B6FA4A1845F87ED7693144169594CD75BFED89BC922C |
| Native `b3 context measure --strict` | 0; 13,567 B always-on, 0 warnings, skill 3,990 B <= 4,000 B (LF), frontmatter unchanged, 6 roles | 1AAF1C24076250EA55F579891A51B98F9F559034A18B5F11A6DBE82066D2DD76 |
| `cargo +1.100.0 fmt --all -- --check` | 0 | E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855 |
| `cargo +1.100.0 clippy --offline --locked --test eval_contracts -- -D warnings` | 0 | E429A577291951E87026AC369ABFD14AF1C0A944EB5A1AE45B7D0A720417AC06 |

Initial native attempts lacked MSVC linker; the failed log E87579A9F1FC1B0AAD3F223A9E6DE687181E109C2B9EBDE0B2C9B80892D11F31 is infrastructure failure, not RED. Supply installed MSVC/Windows SDK paths only in the isolated process. An initial test-literal capitalization mismatch and rustfmt failure were corrected (not evidence of behavior failure). An intermediate 29P/3F full contract run identified wording regressions in standalone/route/reuse-preservation contracts (log 5D2D1BFEA710888DB1902E9284D5EE8A112C61FBAE924D3C77D59EF4B16A43F5). Restore required legacy wording without editing their selectors; final full target passes. The two disposable mutation files were restored byte-identically. No source runtime change, new command/role/dependency or default context increase; runtime tokens UNKNOWN.

## Evidence levels / handoff

- **L1** source presence: existing planning, testing and Build controls; direct/feature intent and packet activation correction implemented.
- **L2** static route trace and native executable structure assertions, including baseline RED and two intended mutants; observed host/agent routing is NOT_VERIFIED.
- **L3** real commands: native exact structural check, affected full contract target, Node public deferred cache tests, strict context, fmt, Clippy. No live agent Build invocation or pre-review implementation trial.
- **L4** bounded deterministic discrimination: bad and narrow rejected, valid alternatives and preservation cases pass. Agent first-pass acceptance, escaped bugs, causal quality uplift, review rounds, actual tokens/cost and full lifecycle **EFFECTIVENESS_UNKNOWN / BEHAVIOR_UNVERIFIED**. The fixture is not evidence of production cache correctness and does not modify the frozen T021 oracle.

AC1/AC2 supported within T014 scope; independent review and cumulative BATCH/FULL evidence remain Parent-owned pending shared checks (T020/T013). No independent self-certification, release, merge or platform-readiness claim.

## Independent-review correction (superseding intermediate guidance only)

Review of ccde48be7f40835fa67922bf419288adefae5e2e identified two activation/preservation defects: the feature workflow Plan still allowed an unconditional inline fallback and Build omitted explicitly promoted work; the compacted direct fast path dropped its authoritative feature/Ship gate reference, including model/effort compatibility and FULL trigger coverage. The expanded structural selector first reproduced the Plan gap (RC101, 0P/1F, "feature Plan must exclude promoted/packetized inline bypass", SHA-256 24D7F921948266F573AC1E69F3C6FDFCF539455D61411B92860901F30D961244).

Correct the feature Plan to allow inline only when unpromoted/unpacketized XS/S LOW; explicitly include promoted work in feature Build and both applicability and pre-edit counterexample rules in the Build method. The direct skill now explicitly uses all feature Fast-path gates (Ship gates as applicable) and every listed FULL trigger, preserving compatible model/effort, final-review requirement, manifest/config, unproven closure, contract, cross-boundary, CI and native recommendations. This is a reference to the relevant gate row, not a nested workflow or extra lifecycle step. No old selector was relaxed. The new exact selector asserts row-specific requirements and the referenced guard predicates.

| Post-review rerun | Actual outcome | External SHA-256 |
| --- | --- | --- |
| Exact selector after correction | RC0, 1P/0F (31 filtered) | 4BE146DB5E1F33D59F9DDBBF86FEB5206CE202F998DE7AF65EB48E3E10DA905B |
| Reintroduce unconditional Plan inline bypass | RC101, intended assertion | 07EEDBD791DB2C87D1775FBFDDC2930A004BFAD936B27622AD7D0E700338EFCB |
| Replace all FULL triggers with contract/CI subset | RC101, intended `fast.contains("any Fast-path FULL trigger")` assertion | 5B55246D68566B60A64F914E0B0C4FDEF4EAC0509BBF726CEA8A74C89EA93832 |
| Restore both files byte-identically; exact selector again | RC0, 1P/0F (31 filtered) | 4BE146DB5E1F33D59F9DDBBF86FEB5206CE202F998DE7AF65EB48E3E10DA905B |
| Full `eval_contracts` | RC0, 32/32 PASS, zero fail/ignored/filtered, 63.45s | 14B1EAF172D69421517CE9625CD64D4A7FCBC3B7385C968108053CF3C1F8B5F8 |
| Strict native context | RC0, 13,567 B always-on; 0 warnings; skill 3998 B (LF) <= 4000 B | EF5734887C87C1E4DC5CB618FBB5AFCF767D9D2BCFB06F73564939672DEAB433 |
| Pinned formatting check | RC0 | E3B0C44298FC1C149AFBF4C8996FB92427AE41E4649B934CA495991B7852B855 |
| Pinned Clippy exact test target, deny warnings | RC0 | 574320036154FFD9CCE42279E98349BD5B48DAA217FCB3B3CFEE84260152825E |

Replayed all four Node TAP variant commands on unchanged public fixture; 20 selected, 16P/4 intended F, 0 skipped/cancelled/TODO, same failure identities and outcome boundaries as above. Raw immutable post-review SHA-256: bad RC1 2P/3F 021F6D972D7D873468E6D778429BCFCBD4D3766BD84DCFC92B34581EF1BD9D25; narrow RC1 4P/1F 959D36F95F4F9A35A0C6AC3AFEBB3AB7E8F339323BB0C40DEDBCC55F361830A8; reference RC0 5P/0F 5C6A1D7054806D0977C3F2DDFE707BFBAED4F4C3DA9FDE552F0DA2E19EE9A274; alternate RC0 5P/0F DF816ED0A64975494C5101CF0BCF8B3BF4440D86689FF1E9085A20CCFE38BAFE. These reruns supersede intermediate guidance evidence for the corrected candidate; prior evidence remains historical. L1-L4 scope and effectiveness limitations unchanged; Parent still owns independent final review and cumulative gates.
