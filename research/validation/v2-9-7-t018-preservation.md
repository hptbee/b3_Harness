# v2.9.7 T018 - preservation and sibling witness acceptance

Disposition: **IMPLEMENTED** (source guidance and public controls); live acceptance behavior and causal quality/convergence improvement **EFFECTIVENESS_UNKNOWN**.

## Activation gap

Parent baseline: commit `35ee4e0c3f1421d2d5a6e4d4b1d67fe5399263ec`, tree `119279b5b528f8f96717aa4e6758736d747978b1` (T017 integrated).

Existing review-quality sections 5 and 6 already require sibling investigation, pre/post comparison, positive/negative controls, and delta+impact re-review. The fixer explicitly asks for RED-to-GREEN plus a preservation control but its compact handoff/status permits a green check to be reported as VERIFIED. Verification step 4 called for rerunning evidence that would catch the defect; it did not explicitly require the applicable preservation and sibling witness identities and results to follow the finding into acceptance. A generic receipt or original-only green could therefore lose the rest of the evidence. This is a source/activation gap, not an observed live-agent escape. A fixer given a preselected verify command and reuse can skip loading verification; canonical review acceptance still applies.

T018 adds the per-finding acceptance rule to canonical review-quality section 6 and verification step 4: original failure, applicable preservation and sibling/valid-lookalike evidence, actual case identities/outcomes, exact candidate and receipt where required. Justify inapplicability; missing required witness leaves the edit FIXED and evidence UNVERIFIED, not VERIFIED or resolved. Candidate drift invalidates affected evidence unless reuse is proved. No universal three-test requirement, new roles, extra mandatory review turns, weakened independence or ledger gates, runtime/schema/receipt change, or always-on growth.

## Executed public control

Windows Node v22.23.2: `node --test tests/fixtures/v297/preservation-witness.test.mjs`. A synthetic shared reader display-count contract is explicit zero -> 0, omitted -> default 10. Each stage invokes the native Node test runner in a separate child and checks exact TAP case identities, outcome, exit, and zero skip/todo/cancel:

| Stage | original: explicit zero | preservation: omitted count | sibling: reused explicit zero | RC |
| --- | --- | --- | --- | --- |
| stage0 | FAIL | PASS | FAIL | 1 |
| stage1 | PASS | FAIL | FAIL | 1 |
| stage2 | PASS | PASS | PASS | 0 |
| alternate | PASS | PASS | PASS | 0 |

12 actual child outcomes (8 pass, 4 expected fail), no skipped/TODO/cancelled. A stage1 original-only command is green but misses two real defects. Alternate correct implementation is independent of the nullish-coalescing syntax. These are known-answer controls for one contract, not observed review rounds or independent tasks. Parent test 5/5 PASS after guidance change. Initial fixture development attempt was 0/5 because nested child inherited NODE_TEST_CONTEXT; corrected environment yielded 4/5 with sole intended structural RED (missing per-finding binding) against original docs; after edits, 5/5 GREEN. No hidden test exclusion. Historical preregistered inputs unchanged.

Fixture SHA-256: `E08E85BD82DD1FC70F399D24DDE3FF8A845A3F45E1851F9380534F56039730C4`.

## Actual native required-case proof

Built exact baseline native sources (unchanged by T018) with Rust 1.100.0 locked offline on Windows. Executable SHA-256 `1C1AE9228D24F640E7C197ECE1B0EED342D6484B730F2835DDEEBF7FFFB1C3B1`. Copied the public witness fixture to a disposable Git checkout; HEAD `3028d8ba4f5c23276e58736b91af3efe410a49f0`; native receipt tree_hash `432847bd9081a4f27fd7b3d5f4d18fc380fc4ba5`. Existing Node event data-URL reporter from native test source; no fabricated stream. Used `guard verify-run --test-results-format node-test-events`, repeated `--required-case 'file=tests/fixtures/v297/preservation-witness.test.mjs|case=<exact case name above>'`, explicit stage assignment inside verified command, and narrow `--test-name-pattern=^original:` where indicated. First five native attempts with inherited stage also gave the expected outcomes; repeated with stage explicitly encoded in command to avoid conflating distinct runtime inputs at receipt reuse boundaries. The six bound attempts yielded:

| Receipt | stage / selection / declared | native RC/status | Receipt SHA-256 |
| --- | --- | --- | --- |
| BOUND_ORIG | 1 / original / original | 0 PASS (1 proven) | 0C9B81D99DDD38190DCF2CF0DF7DFF9C947472F3E8A5E94A452CBCDBCC0208D8 |
| BOUND_NARROW | 1 / original / all | 1 UNPROVEN (command exit 0, target_not_executed_green_sibling) | A4E04657F2129470E41F6D6E14FDFB4EAF72CC03F5C27653C70FA3E13820D0D5 |
| BOUND_STAGE0 | 0 / all / all | 1 FAIL | 7021DB5A997BE11F25BBB3F1B5D692203D18F90D3B1A19B6E4371CB0D5EF9A80 |
| BOUND_STAGE1 | 1 / all / all | 1 FAIL | 756D9741CF6DB10AACAAA7C19C831D0A7088F63EFFA5796BC0ACB2AB5775F30D |
| BOUND_STAGE2 | 2 / all / all | 0 PASS (3 proven) | F7B017EDE09E4A7D990C971472F6DBEAA8CCDCF749087ABD0C547A0868477875 |
| BOUND_ALT | alternate / all / all | 0 PASS (3 proven) | B3F95B08996DCDD963013C8C7BD2AA381AD5326F2CA2C6472B245A6A28470850 |

Original-only proven_cases SHA-256 `56fffc311ad9aee2bcd816bb27e351be43f532bd0e2fca48fb4c01089a6bdd57`; all three `53eaf73655d7b475f78d35cdc77a7ecd7d2990aa03dcea4aaa042b4e463ddaca`. Distinct stage2/alternate command hashes, respectively `c1bc76fca700932e8b7a91c0acd86051503071b14b7e0d76765bf8d5767e45b4` and `597c6fabe4c503d33ec0dc71b3005ea89e8aa6a591900ccdf8efdb20fb05a507`. These are repeated selections of the same three public cases, not new independent defects or proof that native runtime understands finding semantics. Native required-case proof depends on the caller declaring all applicable case identities; there is no new autonomous witness selector.

## Regression and limits

- Rust `cargo +1.100.0 test --locked --offline --test eval_contracts`: 33/33 PASS, 0 failed/ignored/filtered, 68.56s after compile. Native code unchanged.
- `b3 context measure --repo-root <candidate> --strict`: RC0, 13,567 B always-on, 0 warnings; verification skill 3,857 file bytes (cap 4,000). 14 commands, zero dependencies, existing review ledger and receipt semantics untouched.
- L1 canonical source present; L2 source route trace plus RED/GREEN structural control (standalone review, fixer/verification, Ship and Research Ship). No live IDE activation observed.
- L3 actual selected Node case runs and native required-case receipts; L4 bounded witness/selection discrimination, including legitimate original-only proof with explicit limited claim and alternate correction. Live reviewer acceptance, workload quality, escaped defects, review-round reduction, private product behavior and causal lift UNKNOWN. No full release or platform claim.

## Independent review correction (Master Plan v11)

The independent reviewer confirmed a blocking producer-path gap in the first T018 commit `5c0c4eff133297703d05249604490f20963f8e4b`: fixer step 4 still said VERIFIED on green check and its explicit verify_cmd+reuse path skips verification skill. Canonical consumer guidance alone could not close this. Parent integrated Master Plan v11 at `708c1ba2e22695c595251a2501c08cce2834e282`, extending only T018 writable scope to agents/b3-fixer.md and AC1 to the producer route. No other implementation scope changed.

Fixer step 4 now allows VERIFIED only with applicable case identities/outcomes and candidate evidence per canonical review-quality section 6, including explicit verify_cmd+--reuse-from. Missing required witness stays FIXED/UNVERIFIED; return gap/evidence ref by finding, never emit PASS/STOP or re-review PR. The authoritative §6 rule supplies original/preservation/sibling applicability and receipt/freshness conditions without duplicating a universal three-test mandate. Other role instructions were compacted to fit the unchanged role cap; validation-first, defect classification, semantic sibling disposition, preservation rerun, bounded scope, and existing independent review boundary remain.

- Strengthened the existing structural test to inspect producer rule 4 specifically. Against the original fixer with both canonical files already corrected: 4/5 (sole RED: fixer producer missing review-quality.md section 6); after correction: 5/5 GREEN. The four actual staged child matrices were unchanged (12 case outcomes = 8 pass/4 intended fail; no skips/TODO/cancels). Structural assertion only changed after the native receipt controls; their exact fixture SHA above remains historical. Final fixture SHA-256 `6ADA2D4DDDE49B23C7D253469588262039081698A8675C44E369E5D0AF7B36E4`, fixer SHA-256 `34348B70F1A90EAE8A8AF0DA148FF6FB4F2554C6FDDED82DA4E5B5FCF54915D1`.
- First expanded fixer role exceeded native aggregate role cap (11,005 > 10,800 B), causing 10 strict-context contract failures; full eval regression 23/33, RC101. An intermediate compaction measured 10,856 B, still over cap. Final compact role 2,124 file bytes, normalized aggregate role load 10,789/10,800 B, strict context RC0 with 13,567 B always-on and zero warnings. No cap or policy change. Final Node 5/5 PASS + full pinned native eval_contracts 33/33 PASS (74.51s, 0 failed/ignored/filtered, RC0).
- Native executable and six bound receipt controls above preserved; the stage entry, variants, witness assertions, IDs and selected child code did not change. No new runtime selection/acceptance automation or live-agent effectiveness claim.
