# B3 Harness v2.9.2 — Implementation Quality Before Review Validation Record

- **Branch / Worktree:** `feat/v2.9.2-implementation-quality` (`D:/Project/b3_Harness-v2.9.2`, isolated linked worktree)
- **Base Commit (`origin/main`):** `3c36f070b99a40270926f0acfdb91da3c7cc4d8d` (`v2.9.1`, containing landed PR `#102`, `#103`, `#104`, `#105`)
- **Dedicated Run ID:** `20261222-0830-v292-implementation-quality`
- **Scope Boundary:** Interval from authorized task to first review handoff. No edits to `D:/Project/b3_Harness`, `.github/workflows/*`, `Cargo.toml` version/dependencies, or `#102` ownership/freshness policy.

## 1. Static Context Budget & Fast-Path Cost (`b3 context measure --strict`)

| Metric | Baseline (`origin/main` `3c36f070`) | Candidate (`v2.9.2`) | Delta |
| --- | ---: | ---: | ---: |
| `always_on_total` (LF bytes) | `13,636 B` | `13,636 B` | `0 B` (`0` growth) |
| `AGENTS.md` | `2,533 B` | `2,533 B` | `0 B` |
| `rules/*.md` | `5,115 B` | `5,115 B` | `0 B` |
| Skill frontmatters (`39` skills) | `5,988 B` | `5,988 B` | `0 B` |
| `agents_roles_total` (`6` roles) | `10,103 B` | `10,290 B` (cap `10,800 B`) | `+187 B` (`b3-fixer.md` on-demand only; `0` new roles) |
| `workflows/ship.md` | `9,402 B` | `9,456 B` (cap `9,500 B`) | `+54 B` |
| `workflows/research-ship.md` | `9,492 B` | `9,482 B` (cap `9,500 B`) | `-10 B` |
| `max_skill_file` | `3,931 B` | `3,973 B` (cap `4,000 B`) | `PASS` |
| `warnings` | `0` | `0` | `0` |

- **`XS`/`S` `LOW` fast path preserved:** `0` extra required references, `0` extra artifacts, `0` added dispatches, `0` redundant test runs, and `0 B` added to `always_on_total`. Escalation for risky one-line changes preserved.
- **Runtime token & wall-time overhead:** `UNKNOWN / NOT_VERIFIED` offline (provisional small-task target `<= 5%` awaits repeated live paired trials).

## 2. Baseline Gap Reproduction vs Candidate Runtime Evidence

### 2.1 Required-Case Proof Gap Reproduction (Before vs After Guard Changes)

Reproduced against baseline `b3` (`3c36f070`) before editing guard code, then verified against candidate `b3`:

| Scenario (Node `node:test`) | Baseline `b3` (`3c36f070`) | Candidate `b3` (`--required-case` + `node-test-events`) | Evidence Kind |
| --- | --- | --- | --- |
| Empty selection (`--test-name-pattern=nonexistent`) | `VERIFY_PASS` (`status=PASS`, `exit=0`, `log_path=none`) | `VERIFY_CASE_UNPROVEN` (`synthetic_file_pass`, `exit=1`) | Runtime CLI |
| Synthetic empty test file (`empty.test.mjs`) | `VERIFY_PASS` (`status=PASS`, `exit=0`, `log_path=none`) | `VERIFY_CASE_UNPROVEN` (`synthetic_file_pass`, `exit=1`) | Runtime CLI |
| Skipped target (`it.skip`) with green sibling | `VERIFY_PASS` (`status=PASS`, `exit=0`, `log_path=none`) | `VERIFY_CASE_UNPROVEN` (`target_skipped`, `exit=1`) | Runtime CLI |
| TODO target (`it.todo`) | `VERIFY_PASS` (`status=PASS`) | `VERIFY_CASE_UNPROVEN` (`target_todo`, `exit=1`) | Runtime CLI |
| Green sibling only (target never executed) | `VERIFY_PASS` (`status=PASS`) | `VERIFY_CASE_UNPROVEN` (`target_not_executed_green_sibling`, `exit=1`) | Runtime CLI |
| Wrong file / wrong suite / ambiguous duplicate | `VERIFY_PASS` (`status=PASS`) | `VERIFY_CASE_UNPROVEN` (`wrong_file` / `wrong_suite` / `ambiguous_duplicate_target`, `exit=1`) | Runtime CLI |
| Incomplete/truncated report | `VERIFY_PASS` (`status=PASS`) | `VERIFY_CASE_UNPROVEN` (`incomplete_test_report`, `exit=1`) | Runtime CLI (`v292_required_case_proof_portable_b3_schema_and_disambiguation`) + Unit (`src/guard/test_proof.rs`) |
| Unsupported results format | `VERIFY_PASS` (`status=PASS`) | `VERIFY_CASE_UNPROVEN` (`unsupported_results_format`, `exit=1`) | Runtime CLI (`v292_required_case_proof_portable_b3_schema_and_disambiguation`) |
| Failing required suite when target itself passed | `VERIFY_FAIL` (`exit=1`) | `VERIFY_FAIL` (`exit=1`, `failure_kind=command_failed`) | Runtime CLI |
| Proven target alongside unrelated skipped sibling | `VERIFY_PASS` (`status=PASS`) | `VERIFY_PASS` (`proven_cases=1`, `log_path=none`, `exit=0`) | Runtime CLI |
| Plain command receipt (lint/build/non-test probe) | `VERIFY_PASS` / `VERIFY_VALID` | Preserved for command checks; rejected (`VERIFY_CASE_UNPROVEN`) when `--required-case` is demanded | Runtime CLI |

### 2.2 Isolated Three-Stage Regression Replays (Runtime Evidence)

Executed end-to-end through `b3 guard verify-run --required-case ... --test-results-format node-test-events` and `b3 guard verify-check` (`tests/guard_security_and_behavior.rs::v292_three_stage_replays_ui_and_sqlite_prove_narrow_rerun_misses_regression`):

1. **Async UI `A -> B -> A` (`tests/fixtures/v292/ui-selector-race/`):**
   - **Stage 0 (buggy on late error only):** success handler already guards by `seq === latestSeq` (so stale `A -> B -> A` success and valid control both **PASS**), while unguarded error handler lets late error from `B` corrupt state (**FAIL**, RED).
   - **Stage 1 (intermediate fix — fix-induced stale-response regression):** replacing `seq === latestSeq` with a shared `id === activeId` guard fixes late error from `B` (so rerunning *only* the late-error test **PASSES**), **introducing a new regression** on stale `A -> B -> A` success. Running original + related stale-response control **FAILS**, catching the fix-induced regression before review handoff.
   - **Stage 2 (final fix):** monotonic request sequence + `AbortController` on both paths passes all 3 required cases (`proven_cases=3`, `verify-check` `VERIFY_VALID`).
2. **SQLite Transaction Rollback & Idempotent Retry (`tests/fixtures/v292/sqlite-order-tx/`, built-in `node:sqlite`):**
   - **Stage 0 (buggy):** partial write leaks stock (`VERIFY_FAIL`, RED).
   - **Stage 1 (intermediate fix — zero-stock replay regression):** rerunning *only* the rollback test passes (`VERIFY_PASS`), **missing** the `OUT_OF_STOCK` rejection when a previously successful request is replayed at zero stock. Running original + related retry-at-zero-stock control fails (`VERIFY_FAIL`), catching the regression before review handoff.
   - **Stage 2 (final fix):** transactional idempotency lookup before stock check passes all 3 required cases (`proven_cases=3`, `verify-check` `VERIFY_VALID`).

### 2.3 Control Matrix (Distinguishing Static Wiring vs Runtime Evidence)

| Area | Verification Proof | Evidence Class |
| --- | --- | --- |
| Portable `b3-test-results-v1` + params/shard/attempt disambiguation + reuse + tamper rejection | `tests/guard_security_and_behavior.rs::v292_required_case_proof_portable_b3_schema_and_disambiguation` | Runtime CLI |
| Node native `node:test` positive + 9 negative controls + stale invalidation | `tests/guard_security_and_behavior.rs::v292_node_native_test_runner_pilot_positive_and_negative_controls` | Runtime CLI |
| Same task ID across different runs (`#102` cross-run ownership + intact owner reads + independent reuse) | `tests/guard_security_and_behavior.rs::v292_same_task_id_across_runs_preserves_owner_state_and_legitimate_reads` | Runtime CLI |
| Plan/packet fallback (legacy plans unchanged fingerprint), `required_cases` packet & `run-check` handoff | `tests/plan_intelligence.rs::v292_plan_packet_fallback_and_required_cases_run_check_handoff` | Runtime CLI |
| 4-host adapter sync parity (Cursor, Codex, Claude Code, Antigravity) & zero default `b3-implementer` | `tests/adapters_and_hosts.rs::v292_build_method_sync_and_four_host_parity_no_default_implementer` | Runtime CLI (isolated temp-dir sync) |
| Security & parser hardening + External Review R1-1..R1-7 & R2-1..R2-5 (required-case scope freshness and `--ignore-dirty-paths` non-exclusion across verify-run/verify-check/reuse/precommit/run-check under `ALL` and scoped runs, Node skip/TODO directive priority including empty-string `""`, root/per-file `test:summary` count consistency, exclusive concurrent `--test-results-file` lock & pre-delete format check, macOS `/private` & symlink root normalization, OOM/nesting/text caps, PowerShell/POSIX `next_checks` quoting, lossless `|`/`:`/`;` selectors) | `tests/guard_security_and_behavior.rs::v292_review_security_hardening_*`, `v292_r1_*`, `v292_r2_*` + `tests/plan_intelligence.rs::v292_plan_packet_fallback_*` + `src/guard/test_proof.rs::tests::*` | Runtime CLI + Unit tests |
| One Build method wiring, `b3-implement` direct path, Ship/Research-Ship/standalone boundaries, fast path, Bugbot policy, unaffected commands, 12-task pilot manifest + grader | `tests/eval_contracts.rs::v292_build_method_required_case_and_paired_pilot_contracts` + `node tests/fixtures/v292/paired-pilot/grader/grade.mjs` | Static contract + Runtime Node grader |

## 3. Reproducible 12-Task Paired Pilot (`A / B / C`) & Optional Role Decision

- **Corpus & Grader:** `tests/fixtures/v292/paired-pilot/manifest.json` (`2` small edits, `2` business rules, `2` async UI, `2` API/DB, `2` CLI/state, `1` refactor, `1` integration) + out-of-worker `tests/fixtures/v292/paired-pilot/grader/grade.mjs`.
- **Deterministic paired execution & Roadmap 3-snapshot summary (run locally):**
  - `node tests/fixtures/v292/paired-pilot/grader/grade.mjs`: executes real structured `node:test` per-case grading across Stage 0, Stage 1 narrow (`--test-name-pattern`), Stage 1 full, and Stage 2 full for `P05` and `P08`, verifying explicit logical file identity, all declared `required_cases`, unique unambiguous matching, empty-string skip/todo rejection, `ERR_ASSERTION` business-logic failure reasons (rejecting setup exceptions), `manifest_valid=true`, `fix_induced_regression_confirmed=true`, `narrow_rerun_catches_stage1=false`, and `preservation_control_catches_stage1=true`. Verified against 17 tests in `review.test.mjs` (7 R1 + 8 R2 + 2 adversarial regression guards).
  - **Roadmap 3-snapshot reconciliation (`docs/roadmap.md` §"Start measuring with v2.9.2"):** `grade.mjs --run-dir <RUN_DIR>` provides an opt-in local 3-snapshot summary (`Snapshot A` post-Build/pre-review, `Snapshot B` post-review/fixes, `Snapshot C` final grading) from existing run metadata only (excluding source code, prompts, credentials, and raw logs) — kept distinct from Experiment Arms (`A/B/C`). Never infers `verified_completion: true` from completed task rows alone; requires `run_status=PASS`, passing `exit_code=0` receipts, and independent reviewed ledger state (otherwise `false` on failures or `"UNKNOWN"`). Unobserved fields (host tokens, billed cost, defects caught pre-review, escaped defects, human interventions, missing receipt durations) remain `"UNKNOWN"`.
  - Static overhead delta (measured via `cargo run -- context measure --strict`, separate from unrun live trials): `always_on_context_bytes_delta = 0 B`, `dispatch_count_delta = 0`. Live-trial fields in `grade.mjs` remain `"UNKNOWN"`.
- **Live multi-host `A / B / C` trials:** `NOT_VERIFIED / UNKNOWN` offline (first-candidate passes over assigned, gradable passes, missing submissions, environment gaps, confirmed defects by severity/root cause, fix regressions, review rounds, wall time, and tokens by phase through merge readiness are reported as `UNKNOWN`; never inferred from bytes or test counts).
- **Decision on Optional `b3-implementer` Role (Arm C):** **DEFERRED / NOT ADDED by default.** Without measured live incremental benefit over Arm B in correctness, ownership, or total cost, adding a 7th role would add on-demand prompt maintenance without proven value.

## 4. Honest Limitations & Remaining Gaps

- Live Cursor, Codex, Claude Code, and Antigravity IDE sessions, billed runtime token/cost telemetry, and live multi-host 12-task `A / B / C` trials remain `NOT_VERIFIED / UNKNOWN` until executed in live host sessions using `tests/fixtures/v292/paired-pilot/README.md`.
- Integrated `PR A + PR B` (domain engineering) evaluation is outside PR #106 scope and remains pending until PR B lands and both trees are tested together (`docs/roadmap.md` §v2.9.2).
- Remote Linux/macOS GitHub Actions CI runs on PR push; local verification runs on Windows (`rustc 1.100.0`, `node v22.23.2`).
