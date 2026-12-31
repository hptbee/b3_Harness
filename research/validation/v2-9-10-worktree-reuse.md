# v2.9.10 T025 consolidated evidence (current scoped acceptance)

Scope: existing Draft PR #192, base `28f4f281c0eeb1c067c74b0947eab115312717e9`. Reviewed production source `001eb0d8e1d3c2463c1355bfbf3055261996b025`, tree `ede92bd39f98187c8dc8bc5b2e39c18bca36e1f7`. This is a scoped evidence index, not a final frozen-HEAD verification receipt, release decision, or ledger grant. Current targeted checks and T018 remain separate obligations; historical receipts retain their original identities.

## Findings and disposition

| Item | Technical disposition and retained evidence | Current acceptance boundary |
| --- | --- | --- |
| F01 | Approval and verification-receipt invalidation are distinct. Material tree change conservatively reopens mapped approvals and cross/final/specialist coverage; metadata-only valid receipt refresh is uncharged, same-tree approval may survive where native proof permits. No unsafe selective reuse. Frozen selector baseline RC0 after initial missing-linker RC101, receipt SHA256 `8D984819896AC6C22C5259037E3760D71477B95EEF46AF9010B4861BBCA3DC4A`. [Remediation](v2-9-10-remediation.md), [safe reuse](v2-9-10-safe-reuse.md). | Current reconciliation and global review are separate. |
| F02 | Historical PRs #189–#191 and #192 traces distinguish required checks, legitimate revalidation, reusable proof and actual duplication; no unseen tokens or handoff time attributed to overhead. Matched native guard-route parity and receipt controls demonstrate narrow avoidable work. [Overhead](v2-9-10-workflow-overhead.md), [before/after](v2-9-10-before-after.md). | No whole-workflow causal claim. |
| F03 | A scoped staged whitespace check alone does not prove staged scope. Four actual disposable empty/wrong-path/valid/whitespace controls; separate native precommit scope and receipt binding. Original inherited worker-run-id failure retained, corrected process-local env; receipt SHA256 `61CC2D794DDA7D413A06DF0F76361BA7AE32AF05C45B2E8485B08C6454CA086F`. [Overhead](v2-9-10-workflow-overhead.md). | Current task-bound proof and exact full proof not inferred from historical evidence. |
| F04 | Canonical route is recorded separately from actual native commands/RCs/receipts; reading a command definition is not execution. Failed and corrected native attempts preserved. [Overhead/trace](v2-9-10-workflow-overhead.md). | No retroactive claims of execution. |
| F05 | Prior full attempts stopped at 333P/1F/565 unexecuted (config) and 692P/1F/206 unexecuted (dispatch). Reproduced 520 transient PermissionDenied leaf observations over 2048 Windows create/unlink cycles; single typed leaf inspection plus retained ancestor/reparse/exclusive-lock checks. Real contention controls confirm one NEW and legitimate IN_FLIGHT, and held-lock busy RC1 with unchanged ledger/lock until release. Original four-worker interleaving remains unconfirmed; no timeout inflation, retry masking or production dispatch change. [Concurrency](v2-9-10-concurrency-remediation.md). | T020 current targeted rerun PASS; bootstrap transient unconfirmed; T018 full exact-head required. |
| F06 | Prior staged or ancestor receipt is not a committed-HEAD proof. Freeze committed final target and run exact command/current consumer; test parent-negative/exact-positive without changing gate. [Final verification](v2-9-10-final-verification.md). | T018 pending. |
| F07 | Windows local native and prior scoped toolchain results separately identified. WSL had no installed distro and cloud Debian lacked Rust/Cargo at recovery; native Linux and macOS not verified here. Node execution does not establish native Rust portability. [Recovery](v2-9-10-worktree-recovery.md). | Current availability and applicable OS gates must be reported honestly; no inherited waiver. |
| F08 | Same Git identity can classify S vs XS under differing effective sizing and concurrency 1 vs 2. Six native receipt scenarios: four actual checks, two reuses; missing/mismatched input or execution identity forces affected fresh check, without unnecessarily requiring exact HEAD for valid scoped native reuse. [Proof freshness](v2-9-10-proof-freshness.md). | T021 current native static suite 38/38 PASS. |
| F09 | Mandatory applicable ledger preflight on all sizes and entrypoints, native read-only forecast or manual equivalent, actual spend on resume; no repeated init, automatic cap inflation, or mandatory heavy guidance for genuinely ledger-free work. Forecast is hypothetical and reports UNKNOWN for ambiguous/shared-budget inputs. [Ledger preflight](v2-9-10-ledger-preflight.md), [capacity proof](v2-9-10-ledger-capacity-proof.md). | T022 current native static suite 38/38 PASS; actual historical charges and reviews remain mandatory. |

## Worktree lifecycle (T023/T024/T026)

Frozen design and baseline: [design](v2-9-10-worktree-design.md), [native](v2-9-10-worktree-native.md), [correction](v2-9-10-worktree-correction.md). The initial integrated `b2e064e4791c92b5f08ca3c8d10ed8c8c92a1222` was independently reviewed and had a HIGH managed metadata-loss flaw: missing generation/root could be treated as legacy. Disposable RED release incorrectly succeeded; independent managed-token correction reviewed SHA256 `CA6F77AB7A899085CE89CC44C1C53E2288E07BD4404F0EDAB15E8D74C3E3F7CD`, isolated 4/4. Native command/adapter frontdoors and static controls reviewed SHA256 `C9C229AB07D7AE717169C386237D073D4F59AED74B81F888D24D38170C49EB0F`. Follow-up found a genuine old-generation absence compatibility regression after first origin publication; disposable RED RC2 retained. Token-bound legacy pending origin freezes ownership before release record, modern issuance seals compatibility, and old-token replay is denied. Production patch independently accepted, expanded final both-format patch SHA256 `BD2AD93DC8FFD0F12EE35A6C3C68FF8A0060C45F9B528F3FC7460AA648AECCE9`; isolated lifecycle 5/5 and expanded selector 1/1 (eight scenarios). These are scoped isolated observations; actual current integrated T026 and T024 proofs are recorded below, not final full acceptance.

Native semantics: path-based collision identity, repository then namespace locks, exact expected owner token/head/branch, preserved history/cache/worktree files, explicit release for non-PASS and other-namespace owner, PREPARED blocks resume and publication, no active claims/reservations, historical re-adoption only after normal identity/freshness and explicit checks. Recovery only for pristine exact allocation. Both command/adapters lead with native status, no work item read-only. Same compatible binary and state root required; do not mutate managed state using older binaries or manual edits. No new slash command, default context, runtime, dependency or accounting policy. Current actual T024/T026 scoped gate evidence is recorded below; final T018 remains pending.

Illustrative commands (substitute actual observed values, do not switch Git branches automatically):

```text
b3 guard worktree-lifecycle --namespace ship --action status
b3 guard worktree-lifecycle --namespace ship --action release --run-id <current> --expected-token <token> --expected-head <live-sha> --expected-branch <live-branch> --reason <explicit-reconciled-reason>
b3 guard worktree-lifecycle --namespace ship --action reuse --run-id <current-or-none> --expected-token <token-or-none> --expected-head <live-sha> --expected-branch <live-branch> --slug <new-slug>
b3 guard worktree-lifecycle --namespace ship --action recover --run-id <allocation-id> --expected-token <allocation-token> --expected-head <live-sha> --expected-branch <live-branch> --reason <explicit-recovery-reason>
```

Use `research-ship` for the other namespace. For legitimate historical resume, inspect native `run-check --namespace <namespace> --run-id <id> --include-worktrees` and verify identity/ownership/freshness before `resolve-run --namespace <namespace> --run-id <id> --set-current`; release other owner where required. Reobserve rather than blindly retry on contention. On status-only no allocation/adoption. Full instructions: [configuration](../../docs/configuration.md#worktree-reuse).

## Benchmark and evidence limits

Frozen Windows released baseline `edb9a9ce2e2a6c2deac459bf51a638800291db5d`, Windows x64 binary SHA256 `012FFD32313EE4918787B9B9D4B5B6E65D7BD061A9866ECE3C5418E786806C73`. Historical candidate `244c5f252a71e5da71028efedabd1707a6457241`, SHA256 `F9FFD59B679BB985A6976ED581ECBBD360999DD3F3EFC685E034DE67A04B7D79`. Separate replay source `ac2f634eb5803e873306fd5f2adafca1479a908d` / tree `782d1dc62c6759bce6aa8373fa666b2ebc49f4f7`, candidate SHA256 `9759D88A3268B306FAED8E159EF154C52467CCB603A15D0097274178D3422009`, version 2.9.9 still unpublished; do not mislabel this as exact final source. Each cohort 65 matched pairs/130 arms/200 scored native CLI (170 RC0, 30 expected RC2), 40 setup RC0, five counterbalanced repetitions, no discarded attempts. Replay observed 45.10%/48.12% narrower mean guard-route wall reduction and 2→1 calls; receipt route 10→5 actual checks and 21.89% less mean wall. Initial forecast and growth timings mixed; no general native speedup. Actual raw manifest SHA256 `E030B6EF31A385BE7DE34023651F20E98E2D976E24F82EB5941E786ED8654D09`; individual raw hashes and complete measurements retained in [benchmark](v2-9-10-before-after.md). No fresh model benchmark, representative XL or causal first-pass quality/review-round improvement, live host/IDE timing, model latency, runtime tokens or provider billed cost demonstrated. UNKNOWN/NOT_EXPOSED is not zero. Historical model cohorts and OBS-01/02 preserve original limitations; no new grader protocol claim. [Quality](v2-9-10-quality-comparison.md), [observations](v2-9-10-observations.md).

## Current acceptance and release boundary

This consolidated current scoped evidence is not a final PASS. Actual integrated prerequisites and independent reviews are recorded below. Exact committed T018 full proof, current formal ledger and consumer checks, platform-specific outcomes and remaining blockers must be reported after freeze. Historical Windows full/proposal and scoped successes do not substitute for final receipt. Hosted Actions owner-deferred; no automatic Ready, merge, tag, publish, installed replacement, or next milestone. Preserve all failed/partial attempts and privacy of raw artifacts; only hashes and scoped findings disclosed here.

### Current integrated native prerequisites

At 44ed16037d7525106b903e34c51e143fdc80a345 the new candidate binary reports all 15 prior task proofs valid, no stale/unproven task, and T025 eligible. The independently reviewed source remains exactly 001eb0d (later commits are report-only). Actual cumulative whitespace check against 28f4f281 RC0. T026 receipt is for the final legacy correction, not the earlier incomplete fix.

| Task | Actual current witness | Native duration and receipt SHA256 |
| --- | --- | --- |
| T012 (F03 scope/receipt) | Retained current scoped precommit selector; unchanged watched inputs | 22393 ms; AC49B1A5EA2693DDAD21CBBAA0B097A78EE5179C365C78FCF60B8A31EEC7DB98 |
| T013 (feasibility) | Actual T013#13 selector, independent accounting/source review | 15890 ms; 245D44DF29DF80964EBC5E083547BB8CF1691774501A5F1416A4A745A53E5D61 |
| T014 (F01 reconciliation) | Current native reconciliation receipt, unaffected watched inputs | 51890 ms; 234F169213BDDAA5C7CEED404AC2525949F6B732737D274960924F7556161FF8 |
| T016 | Current canonical/static suite 38/38, five expected omission negatives from independent fixture | 60968 ms; A8014B32825FBA0A3053C47D14CF2288A1D1C86506FA850F73A7E31B90C7C290 |
| T017 | Actual 65-pair replay, independent recomputation and integrity | 231 ms scoped report receipt; D9DDEFD38098ECE31BE5C1456F8BB33D7E615B5C9182965B20011F231DE2CB0A |
| T019 | Actual current native inventory and unchanged real 6/12 ledger read-only check RC2, no capacity grant | 179 ms plan receipt; D5AB0B9BDBACEACC991B080AAB9E26DA45B2A40A542D08E4C2FF8D3DEC468BAD |
| T020 (F05) | Actual eight targeted runs 14 passes (2+1+6+five exact), no failures; native exact primary | 2762 ms; 29AC0A4368C6856F2810BDB1212285F93E42B2DAE32CCB8764A48F37F00510E6 |
| T021 (F08) | Actual current static 38/38 | 57335 ms; F058FEFDEA2A34A81CE1127397B1F092EA77F6309EEAEAFEDD5A46EA53592CE7 |
| T022 (F09) | Actual current static 38/38 | 56999 ms; 89B7E4297DFEB9A47A25F24C4D808850ABA5D98DCBC757E96240CEAB848F5D3D |
| T023 | Current frozen design report proof and independent ACCEPT | 189 ms; 632F2AFBEE1F3A8E5090D480662665AB29CF333BC33BF57F11BEC6A571A5F909 |
| T024 | Actual current lifecycle primary, six exact supplemental 1/1, native read-only status RC0; strict context 13,567 B/0 warnings | 53141 ms; CA3F6BFD6728846849A7CF3B723BCDEF1597C3BCC6E70392893650DFAA416CF4 |
| T026 | Actual native final legacy correction, independent security/architecture ACCEPT, prior separate RED/GREEN retained | 59561 ms; 5D707DC9D2FD40E0DB43EF90DAC3954B468445DF90EDBA2A8B39B24BDFAC7C85 |

F06 independent disposable actual same-tree parent/empty-descendant control: parent-target exact full consumer rejected RC2 VERIFY_STALE on descendant; ancestor-permitted/working check RC0, exact descendant receipt RC0; actual native fixture ledger rejected stale parent receipt RC2 without changing bytes, then lawful exact receipt-only refresh accepted RC0 with charges unchanged 1/5. This demonstrates the contract, not current campaign ledger acceptance. Final committed T018 target will be checked separately.

F07 separate current platform re-probe: Dot Cloud Debian 13 (trixie), x86-64 kernel 6.18.64, Node 24.24.0, npm 11.21.3, Git 2.56.1; cargo/rustc/rustup not found, standard toolchain dirs absent. Native Linux NOT_VERIFIED; no installation. Existing incomplete cloud checkout left intact. Node24 exact final test is a separate applicable gate, not Linux native Rust proof.

Independent plan reviewer ACCEPT the consolidated evidence and pre-freeze T018 report contract; exact current final review remains separate. No ledger reset, cap change or publication.

### Current bounded tier-invariant correction after ef84060 full RED

Exact failed full receipt retained (538P/1F, 449151ms), canonical root cause and two targeted final PASS documented in [F08 proof freshness](v2-9-10-proof-freshness.md). Final 6498 B within unchanged 6500 cap, all existing tier/F01/F08 assertions retained, no Rust/test changes. Current affected scoped proofs actually revalidated, T017 measured inputs and raw evidence unchanged (no repeated scored run). Current receipt identities:

- T012 duration_ms=24717 SHA256 C43CC2F857D950DA504F59A76245AD93A3C1782CDF74EDB7F80A020804AC828D
- T014 duration_ms=65727 SHA256 6F3265EB2F226A02C177433732B59B69CFBC33E5EDA10856D8CAA3365C16B3A0
- T015 duration_ms=57253 SHA256 01F4EA340017AA84A67BA2E0E4D22E395B4CC8BF2809EEF0E69F6B4F54848364
- T017 duration_ms=186 SHA256 37FC5097BD77F6960DE625088F81DDC73AD0E5B78CF7BF37F8E1B5E27FAAF6E2
- T021 duration_ms=57762 SHA256 9C64D5FE2CF0CDC6D5772F989C6901D71AC95BFD304883235B7B9298972E7D19

Owner explicitly authorized native exact cap47 from the prior frozen scope; actual adapt-capacity RC0 preserved six historical charges, remaining41, no gate acceptance. Reconcile the next committed exact candidate without additional increase. Final exact T018 still pending.

### Formal review findings after corrected 67a8682 candidate

Actual independent U05–U10/U12–U14/U16–U22 except U15 and U11 had no confirmed blocking findings at exact 67a8682; U15 MEDIUM final gate proof-input shortcut, U11 LOW missing explicit clean lifecycle mutation. Actual bounded T022 correction 7c1da5a, independent delta ACCEPT, strategy5200B and clean requirement. T024 Unreleased complete at356ea8c, source/tests unchanged, current native scoped proof. All actual affected proofs revalidated:

- T015 duration_ms=57932 SHA256 48EBE36397C7869856CC9C80420698C9E7915127C156B6978D813904C385687B
- T016 duration_ms=58026 SHA256 67E0CBB47A47711C6196C492E78D29CF9295116F44DFC84BDB0AF57C3EFC5CFA
- T017 duration_ms=209 SHA256 74AE1502AA1D2BDD40CA42A6826087923ECE3E6E2A6E37CC6049F7C48187BED0
- T021 duration_ms=57466 SHA256 A37BDAA00E1BBD3AA233E44105C71EB09BE73A9227CF9D9E4D12B2FA9E64200B
- T022 duration_ms=57934 SHA256 4CBB8A4945685C09FA6DD0D63936943FC189FDE7699FD06276DA13665AB85764
- T024 duration_ms=55344 SHA256 6B31ABEC05C323A4706F361B99016D8CD15D8C6743BF5526C070392844AE602B

The 67a8682 exact full attempt was interrupted by the parent early upon actionable findings; actual host command terminal RC1, no completed native full receipt/log. Two native bare destination verification claims remain RUNNING_OR_ABANDONED; independent source review confirms no supported inline recovery command in current CLI, retain claims, no manual delete/force/new run. Owner recovery decision pending. Prior actual static unit reviews are historical source evidence only; no formal native charges or approval fabricated without current exact receipt. Actual owner-approved cap47/spent6 preserved; no additional increase. Exact final candidate and mandatory T018 coordination/verification/governance remain blocked until supported recovery or independently authorized technical evidence; no release.
