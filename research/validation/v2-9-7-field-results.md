# v2.9.7 T011 — field controls, host/platform coverage and measurement limitations

## Identity and evidence boundaries

Exact integrated baseline `226c7c48110421c885e119b42be50ceb07adf0d5`, tree `2dfa9a6eef38943a12c238bf15c944868b68eddf`, master plan v3. T001–T010 integrated. Prior T002 exact full suite at `26c5fec34fc92a8b7f6643066aa85af72cad3344` is actual 824/824 locked Rust and both Node 82/82; scope and test-runtime identity are checked rather than relabeling old receipt as current verification. T010 actual audit and T008 corrected fixture evidence retained. Cumulative exact release-candidate verification is T013.

### Evaluation protocol and claims

No blind evaluation started. Prior T011 v2.9.6 eight per arm remained 0 attempted/exposed/gradeable; worker-tool-wide grader/answer-key isolation was not established. This campaign does not expose heldout keys, assert blind isolation, or reinterpret the six public reviewer-only v2.9.6 pairs (tied 4/4 seeded roots in both arms). Public deterministic fixture controls are answer-visible and measure test sensitivity and actual guard decisions, not matched live B3 implementation/review effectiveness. Denominator for a paired live lifecycle experiment is unavailable (0 qualified paired observations); an undefined estimate is not zero improvement or evidence of equivalence.

| Roadmap hypothesis (not a release gate for optional measurement) | Valid denominator/input needed | Observed result |
| --- | --- | --- |
| >=85% first-pass acceptance | independently adjudicated accepted A / matched real tasks | UNKNOWN / NOT_VERIFIED (0 qualified paired live tasks) |
| 50% fewer pre-review defects | confirmed initial defects per comparable matched task opportunity | UNKNOWN |
| 70% fewer HIGH/CRITICAL defects | confirmed severity at initial candidate A, same oracle and opportunities | UNKNOWN |
| 70% fewer missed requirements | accepted original requirements and independently adjudicated omissions, matched tasks | UNKNOWN |
| 60% fewer missed edge cases | fixed comparable edge oracle and independent misses | UNKNOWN |
| 40% fewer review/fix tokens | same paired verified outcome, all review/remediation attempts and actual host token meter | UNKNOWN |
| 30% fewer total tokens | all planning/build/review/verification/retry tokens, measured host billing or runtime counts | UNKNOWN |
| <5% extra elapsed time on small LOW tasks | matched live XS/S LOW end-to-end elapsed time with wait and intervention distinguished | UNKNOWN |

No causal reduction in review rounds, residual defects, false positives, escapes, total cost or latency has been established. Counts from public controls below do not estimate these hypotheses. Keep mandatory verification and independent review gates; no default-context growth. OBS-01/02 remain v2.9.9 investigations, not implemented here. GitHub Actions DEFERRED_BY_OWNER.

## Windows native host adapter checks (AC1/AC2)

Frozen revision 226c7c48110421c885e119b42be50ceb07adf0d5. Local Windows x64; Git 2.47.0.windows.1; b3 2.9.6, published release ed2bd43cf9afd6362ae8137a12b6cb692a9c6b78, binary SHA256 C7BAB2D69BE8C406CF192F192D6A843AC43C4C148092347DA8D36545C08A8724. git diff --name-only release HEAD -- src Cargo.toml Cargo.lock had no output: equivalent runtime source, not a claim of a new candidate build. Four separate fresh public source fixtures extracted from exact HEAD with git archive; each had explicit B3_HOME and repo-root; B3_CONFIG_PERSONAL redirected to isolated root and B3_SKIP_CONFIG_INIT=1. No real host configuration, product checkout, global install or IDE was modified; no prohibited CLI or paid model was invoked.

| Host | Dry-run expected RC0 | Missing verify-only expected RC1 | Actual isolated sync RC0 | Post-sync verify-only RC0 | Host runtime/version |
|---|---|---|---|---|---|
| Cursor | PASS | PASS | PASS: 3 NTFS junctions, 5 rule wrappers | PASS | Cursor command present; live version/runtime UNKNOWN |
| Codex | PASS | PASS | PASS: 39 flattened skill junctions | PASS | CLI not invoked (owner prohibition); live version/runtime UNKNOWN |
| Claude Code | PASS | PASS | PASS: 39 skill junctions + agents junction | PASS | CLI not found on PATH; live version/runtime UNKNOWN |
| Antigravity | PASS | PASS | PASS: 6 manifest paths resolving to 39 SKILL.md entries | PASS | CLI not found on PATH; live version/runtime UNKNOWN |

Each host ran b3 sync --host HOST --repo-root FIXTURE [--dry-run | --verify-only | no switch | --verify-only]. All 16 expected exit statuses observed, including four genuine missing-adapter rejection controls. Logs explicitly distinguish filesystem verification from live host discovery. Native B3 sync checks are not Codex CLI invocations. Command presence/absence is PATH discovery only and not proof of installed IDE availability or effective host version. No host UI, LSP, live slash/skill discovery, live hook execution, host compaction, actual model/effort, token or billing evidence obtained.

Frozen exact Rust contract: cargo +1.100.0 test --offline --locked --test eval_contracts commands_and_command_skills_canonical_contracts -- --exact, CARGO_BUILD_JOBS=2, external target, process-local VS BuildTools 14.51.36231 and Windows SDK 10.0.26100.0. Cargo 1.100.0 (3acc79c0c), rustc 1.100.0 (0ef1bc386), host x86_64-pc-windows-msvc. RC0; selected 1, passed 1, failed 0, ignored 0, 29 filtered. Existing canonical command/command-skill contract preserved. Native b3 context measure --strict --repo-root FROZEN_ROOT RC0, 13,567 always-on bytes, 0 warnings, no default-context growth; 2,999 B context-routing on demand; telemetry static_file_bytes_only, runtime_tokens UNKNOWN.

### Required / optional / unavailable

adapters/README.md, docs/evaluation.md and docs/roadmap.md document all four host mappings. The release supports Windows x64 prebuilt; Linux/macOS source build scope remains documented, including POSIX symlink behavior. Configured release targets are not evidence of published assets. Non-Windows platform runtime evidence is outside this Windows track; defer to separate platform track only if actually observed. T011 AC2 and v2.9.7 roadmap acceptance explicitly require platform and live workflow checks over documented support scope; all four host live representative workflow observations remain NOT_VERIFIED here. Historical Codex Desktop model dispatch smoke and Antigravity pilot are narrower non-current observations, not current full host workflow PASS. Optional provider-reported metering, percentages, cost, and latency hypotheses remain UNKNOWN and alone do not block. Mandatory live/platform gaps DO block readiness: draft final PR, not PASS. **Historical T011 policy:** superseded for live IDE workflows only by the owner-approved [release validation policy](../../docs/roadmap.md#release-validation-policy) effective v2.9.7; live IDE results remain OPTIONAL / DEFERRED_BY_OWNER / NOT_VERIFIED, while macOS and other required platform evidence remained mandatory at that checkpoint. T023 subsequently makes local macOS applicability conditional under the same canonical policy; Windows/Linux and other required gates remain mandatory. This changes neither the historical observation nor its NOT_VERIFIED status. No inferred host efficacy or optional metric result; KEEP proven native mapping and existing guidance, no runtime edits justified by these controls.

Evidence index: adapter-results.json records exact args/RC; individual *.log files record actual stdout/stderr; canonical-contract.rc captures RC; rust-version.log records tool identity; evidence.sha256 hashes the report and those receipts. Fixture archive is a reproduction input, not a production artifact.

Independent host track SHA-256 `DF37232242B1DC1C07E4CB47FF594F2707FE3610E60DA2B81428EC089A5EF5E7`; external 23-entry evidence manifest `491E23B25307CEDEA38001BB296346CC8B52DCF9B13FE860307C2BCE63CC5C87`.

# T011 AC1 — public repeated field controls

Baseline inspected: repository HEAD 226c7c48110421c885e119b42be50ceb07adf0d5. No tracked or untracked repository files edited. Fresh isolated copies of frozen public synthetic fixtures; Windows Node v22.23.2. Existing T001 and T010 manifests and every listed artifact verified (98/98 and 20/20). Copied all 13 frozen formatter and 7 cross-module source files byte-identical (source.sha256). No source modifications except copying each formatter variant to the active format.mjs in the disposable directory. Public known-answer calibration, not blindness, independent host activation, or a matched implementation lifecycle.

### Formatter/impact controls

Selection frozen before execution (selection.json and trace.txt): path and module identity trace from format.mjs label through screen.mjs/format.test.mjs, re-export index.mjs through print.mjs/invoice.test.mjs (unchanged consumer), and dynamic.mjs with dynamic.test.mjs's concrete runtime ./index.mjs argument. Unrelated same-name module and namesake.test.mjs excluded from known closure, included in full control. Arbitrary dynamic closure remains unproven; widen to full here, not a claim that native symbol advisories resolve it. Reviewed integrated T002/T003 guidance. Frozen historical T001 actual selected-known and widened logs establish the same 3-file known selection and 4-file full selection. Repeated manual trace matches the baseline's choices, not an automatic native test selector.

Commands: separate node --test --test-reporter=tap plus explicit file lists: narrow = format.test.mjs; both = format.test.mjs invoice.test.mjs; known = both plus dynamic.test.mjs; full = known plus namesake.test.mjs. 16 actual invocations, 40 leaf outcomes (31 pass, 9 intended fail), 0 skipped/todo/cancelled. Each cell pass/fail (exit code).

| Variant | Narrow | Both | Known | Full |
|---|---:|---:|---:|---:|
| original | 0/1 (1) | 1/1 (1) | 2/1 (1) | 3/1 (1) |
| incomplete | 1/0 (0) | 1/1 (1) | 1/2 (1) | 2/2 (1) |
| repair | 1/0 (0) | 2/0 (0) | 3/0 (0) | 4/0 (0) |
| alternate | 1/0 (0) | 2/0 (0) | 3/0 (0) | 4/0 (0) |

Original missing undefined is detected by every selection; incomplete narrow wrongly passes, misses zero and dynamic-zero assertion failures (2 synthetic failure leaves, not 2 independent defect roots). Both detects zero but misses dynamic-zero (1 leaf); known/full detects both. Repair and alternative pass all. Narrow selects 1/3 concrete consumers, misses 2/3; both selects 2/3 misses 1/3; known and full select 3/3 misses 0. Narrow/both/known include no unrelated test; full adds 1 unrelated passing namesake per run, justified conservative dynamic closure control; 4 extra executions across four variants, not a claim of waste or measured cost. These are four variants of one fixture, not four independent product tasks. Frozen T001 baseline actual known/full selection and outcomes tie repeated integrated manual choices. Comparison against deliberately narrow negative control demonstrates the importance of closure checks, not a v2.9.7 effect or reduction in escaped product defects. First-pass recurrence, actual escaped defects and corrective review cycles UNKNOWN.

### Representative multi-module UI/API and transaction control

Fresh exact copies of shared.mjs, service.mjs, api.mjs, ui.mjs, events.mjs, store.mjs, cross.test.mjs from T010. All 3 VARIANT values (broken/correct/alternate), each actual node --test --test-reporter=tap cross.test.mjs, 10 selected leaves and 0 skips/TODO/cancelled per run:

| Variant | Pass/fail | Exit |
|---|---:|---:|
| broken | 3/7 | 1 |
| correct | 10/0 | 0 |
| alternate | 10/0 | 0 |

Broken rejects C01 nullable DTO, C02 status, C03 typed error envelope, C04 unchanged UI real API consumer, C06 actual event wiring, C07 incompatible simulated revisions, C08 real node:sqlite item/outbox transaction rollback. C05 mock passes despite real UI/API failures, C09 happy path passes and C10 unmatched revision rejection passes. Correct and alternate preserve all ten test outcomes, including alternate compatible revision/order. Full coverage of 10 selected leaves, 0 missed observed leaf checks, 7 intentionally failed leaves, not seven necessarily independent production defects. No executed narrow/mock-only comparison beyond actual distinct test outcomes; no additional unrelated check identified by this fixture. No actual external HTTP, sockets, real multi-process service traffic, product code, or live host verified. Same historical T010 result (3/7, 10/0, 10/0); no demonstrated increase in effect.

### Recovery evidence carried without duplicate execution

All prior artifacts hash-verified: T008 baseline 106/106 and supplement 33/33; T010 state 15/15. Actual git diff --name-status RC0 empty from 68156607fba1c0ee522f03bd94e669fb633af37f to current on src, tests/run_intelligence.rs, Cargo.toml, Cargo.lock; from 76911f71cc90e2ce206cf5fb69648712f9353d1f to current on src, tests, Cargo.toml, Cargo.lock, build.rs (source-equivalence.txt). These are prior actual source-equivalent observations, not new exact-candidate receipts.

T008 s41_v27_resume_recovery_trimming_priority_decisions_unindexed_findings_and_parity: final short 19, ordinary 54, long 56 recovery-size scenarios each selected 1, pass 1, fail 0, ignored 0, RC0; prior raw marker mutation RC101. T010 six exact historical selectors each RC0, selected 1, PASS 1: s29b_resume_packet_isolated_output_ready_and_removed_worktree; post101_a08_controls_cross_namespace_live_owner_and_concurrent_process_race; pr102_r4_01_reassigned_task_blocks_stale_verification_across_lifecycle; literal_none_identity_survives_dispatch_and_recovery; concurrent_first_init_adoption_prune_and_lock_semantics; pr104r13_dispatch_path_validation_unified_roundtrip. No new runtime sessions or full suite run. Context trimming or state fixture coverage is not real host auto-resume evidence.

### Measurement disposition

19 fresh commands and 70 total leaf outcomes (54 pass, 16 intended fail), no skip/cancel. Separate selection counts, deliberately missed concrete consumers, triggered synthetic failure leaves, unrelated added control checks above. Public nonblind repeated calibration supports KEEP of existing closure guidance and targeted controls; baseline and integrated manual selections tie. No matched blind lifecycle or denominators for first-pass acceptance, relative pre-review defect/high-critical/missing-requirement/missed-edge reduction, review/fix token reduction, total token reduction, LOW elapsed overhead, corrective review rounds, production escapes, false-positive rates, or actual user/host effectiveness; all UNKNOWN/NOT_DEMONSTRATED. No quantitative quality/cost improvement claim. Actual native evidence is historical source-equivalent only, provider evidence and GitHub Actions not run. Report and raw logs in external evidence bundle; hashes in evidence.sha256.
Independent repeated field track SHA-256 `1BF716E2238F3586A977B5E459DAE77F212CDEDBA9B247242D10D2DA295D954E`; external 47-entry evidence manifest `0CF89171495596937FB882D2DDC9320D74FA9B76CDE5BE2EFCCEBB003E4AC0A7`.

## Supplemental Linux native evidence (independently verified)

Actual cloud Linux x86_64 Debian 13.7, kernel 6.18.64, Git 2.56.1, exact detached clean source at `226c7c48110421c885e119b42be50ceb07adf0d5` / Git tree `2dfa9a6eef38943a12c238bf15c944868b68eddf`. No Rust was initially present. An optional isolated validator toolchain was set up in external process-specific CARGO_HOME/RUSTUP_HOME, using worker-verified official SHA-256 sidecars (rustup-init `dd881cd289f588cae10e098b675fe77e2dc66cba7246a2ef2381f33a0f363c13`, pinned channel manifest `3051e859570f64a8c5acb9d09e87425db52c7d97287c67e8f6d57d7d34ef9258`). Independent reviewer checked actual retained checksum files and isolated settings: Cargo and Rust 1.100.0, rustc commit `0ef1bc386059596dada8fb65b50425aab2ea637a`, minimal components; no automatic PATH/profile change. This was one optional external validator setup, no new dependency or installation requirement for B3.

- `cargo +1.100.0 build --locked --offline --release` PASS RC0 (1m53s). Actual ELF x86-64 binary `b3 2.9.6` RC0 SHA-256 `45906f819fc8a4621107e75e1b72b408f20599f6dc02fed0b91228054c71ce52`. This is the pre-version T011 exact source revision, not a v2.9.7 artifact or distributed binary.
- `b3 context measure --repo-root . --strict` PASS RC0, 13,567 B always-on, zero warnings; runtime tokens UNKNOWN. Source clean before and after.
- Four actual exact native targeted tests (each 1 selected/1 passed/0 failed/ignored, RC0), via `cargo +1.100.0 test --locked --offline --test <suite> <selector> -- --exact`:
  - plan_intelligence::v291_g4_planner_orchestration_and_historical_b3_scenarios_28_to_44
  - guard_security_and_behavior::receipt_type_symlink_transition_invariants
  - guard_security_and_behavior::f07_unix_real_git_embedded_quotes_and_unicode_filenames
  - guard_security_and_behavior::f08_unix_literal_tab_filename_rejected_by_control_char_validation

Independent Linux review PASS, all 9 artifacts recomputed against manifest. External report `47b28d642f9b8ac7c82ffcd7c19fa143a507dbbdb22d77c8ee009e62b86b2232`; immutable manifest `89d7c9328baae633487e1522819e1b2d3d7a9dc51a1ef61468773022806e4f45`; build/smoke log `e071d0f310e84fb829c14cc492bc00cecb111642fbfaa6bf9deebf30c5610b87`; targeted native log `6790d3c3c36bf4c4ba507b461a60d449db37868f814763627d7458847b00f3ab`. Linux MSRV 1.75, full-suite and source-build installation/rollback final version not run in T011; macOS runtime NOT_VERIFIED. No actual live IDE or host-owned workflow activation evidence; no hosted Actions. Preserve Linux validator for T013 exact candidate checks; never treat this prior build as final-head proof.

## Overall field disposition and mandatory readiness gaps

- **KEEP** existing guarded navigation/test selection, diff hygiene, delta review, diagnostics, regression replay, runner-neutral proof, and test-only Windows s41 fixture correction. No proven gap requiring a new tool, role, dependency, or always-on instruction.
- Public recovery and field controls show defect sensitivity and actual native behavior; manual baseline and integrated known-consumer selections tie. All measured statements remain scoped; no quantitative quality/review-round/efficiency claim. Blind trial remains BLOCKED/UNKNOWN due to lack of tool-wide isolation evidence.
- Windows native adapter wiring and source checks observed, Linux source build and four targeted native cases observed; representative live slash/skill/hook/workflow execution on Cursor, Codex, Claude Code and Antigravity over documented support scope is **NOT_VERIFIED**, not equivalent to adapter configuration. Actual macOS source/platform behavior NOT_VERIFIED. Final candidate Windows/Linux gate evidence must be updated at frozen v2.9.7 SHA; no unsupported downgrade of documented support.
- **Historical T011 disposition — mandatory live/platform evidence missing: final release readiness could not be marked PASS at that checkpoint. Current applicability follows T023 and the canonical policy; unresolved mandatory evidence still blocks.** Continue T012/T013 technical checks and prepare exactly one draft cumulative PR with full results/residual limitations. Optional metric hypotheses and owner-deferred hosted Actions are separate, not a reason to fabricate coverage. Do not merge/tag/publish/release.
