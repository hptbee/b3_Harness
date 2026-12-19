# v2.8.1 Daily Command Optimization validation

Baseline: `main` at `7c1766c` (v2.8.0 release bump over merged PR #97 `7c53a30`, with v2.5.1, v2.6, v2.7, and v2.8 integrated).

## Root causes and changes

| Area | Baseline defect / inefficiency | Fix delivered |
| --- | --- | --- |
| `b3-review`, `b3-ship` (`src/guard/inventory.rs`, `skills/engineering/code-review/SKILL.md`, `workflows/ship.md`) | `review-inventory` omitted `recommended_verify_scope` and `verify_scope_reason`, forcing callers on `L+` diffs (and Ship) to invoke a redundant second git diff/scope pass (`diff-scope`) before `verify-check`. | Reused `scope::recommend_verify_scope` in `review-inventory` and allowed either matching `diff-scope` or `review-inventory` for `--expected-scope`. |
| `b3-research-ship` (`commands/b3-research-ship.md`, `adapters/command-skills/b3-research-ship/SKILL.md`, `workflows/references/research-ship-resume.md`) | Command and adapter stubs directed `resume` to `resolve-run` before read-only `run-check --namespace research-ship`, contradicting `research-ship-resume.md`. Minor `Depends_on` drift. | Aligned both stubs to run read-only `run-check --namespace research-ship` before `resolve-run --set-current`; normalized `depends_on:`. |
| `b3-pr-resolve` (`skills/engineering/pr-feedback/references/{thread-lifecycle,github-adapter}.md`) | Docs implied `DUPLICATE` threads resolve once `primary_thread_id` is resolved, while `src/pr/github.rs` enforces that `fix_commit` touches `thread.path` (defense-in-depth). | Documented the exact `fix_commit` path requirement without weakening remote mutation checks. |
| `b3-review` (`review-loop/convergence.md`, `skills/engineering/code-review/SKILL.md`) | Read-only standalone `/b3-review` did not explicitly forbid creating `~/.b3/state/` runs, receipts, or ledgers. | Clarified that standalone read-only `/b3-review` only reads existing ledgers/receipts and reports `UNKNOWN / INCOMPLETE` when `required` lacks fresh proof. |
| `b3-ship` (`workflows/ship.md`, `commands/b3-ship.md`) | Stale `.b3/pr-feedback/` ignore path (actual path is `<git-common-dir>/b3/pr-feedback/`); `commands/b3-ship.md` omitted `new-run`/`resolve-run`. | Corrected the state-path note and aligned command stub wording with `adapters/command-skills/b3-ship/SKILL.md`. |
| `b3-refactor` (`commands/b3-refactor.md`, `adapters/command-skills/b3-refactor/SKILL.md`) | Missing explicit reuse phrasing for matching guards and `verify-run --reuse-from`; `INCONCLUSIVE` lacked cross-reference to `UNKNOWN / INCOMPLETE`. | Added concise reuse phrasing and `INCONCLUSIVE (UNKNOWN / INCOMPLETE)` while keeping both files body-identical. |
| **F07** (`src/guard/plan.rs`, `src/guard/runs.rs`) | `runs.rs` accepted campaign phases `A`, `B`, and empty `none` as unit verified output stages while `plan.rs` only supports `C..=K`, crashing `run-check` with `PLAN_CHECK_FAIL` or emitting unusable `ship_avail`-only entries. `run_dispatch` also matched `ns_dir.ends_with("research-ship")`. | Exposed `plan::canonical_research_output_stage` (`C..=K`), validated output-producing rows in `evaluate_task_proofs` with `INVALID_RESEARCH_OUTPUT_STAGE(phase)` / `MISSING_RESEARCH_OUTPUT_STAGE`, and switched `ns_dir` checks to `file_name()`. |
| **F08** (`src/guard/paths.rs`, `src/guard/packets.rs`, `src/guard/verify.rs`, `src/guard/runs.rs`) | Task-ID comparisons used `eq_ignore_ascii_case`, `find_task_receipt_candidate` used direct case-insensitive FS lookups, `evaluate_task_proofs` accepted `task_id=full|batch` without checking `scope` (and later accepted `FULL` with `batch` scope), and `verify-run` could skip rewriting or delete sibling case-variant receipts on Windows/macOS. | Enforced exact case-sensitive task identity across write-ownership guards, directory-enumerated receipt discovery, `FULL`→`full` / `BATCH`→`batch` `ReceiptSummary.scope` checks, `same_dest` task-ID matching, and `check_case_collision` fail-closed protection. |
| **F09** (`src/guard/verify.rs`) | Same-destination reuse (`--reuse-from self`/`auto` or CSV) could overwrite an existing receipt's `task_id` with `unknown` or a conflicting ID — or overwrite a destination receipt belonging to task A when a sibling receipt matched task B. | Added `check_dest_receipt_task_id` (after `check_case_collision`) before reuse lookup and before writing a reused receipt, fixed `canonicalize` dual-`Err` comparison (`matches!((Ok, Ok))`), and added failing-first plus sibling-match/`self` regression tests. |
| **F10** (`src/guard/packets.rs`, `src/guard/runs.rs`) | `find_task_receipt_candidate` re-enumerated `<run_dir>/evidence` and explicit parent dirs per task (`O(N × M)` syscalls during `run-check` and packet rendering). | Replaced repeated directory reads with a per-inspection, in-memory `EvidenceDirIndex` (zero persistent cache) that checks `symlink_metadata` before `is_dir()`/`is_file()` and validates exact case on every parent component up to `run_dir`. |
| **F11** (`workflows/ship.md`, `workflows/references/static-analysis.md`, `skills/engineering/verification/SKILL.md`, `src/guard/inventory.rs`) | `static-analysis.md` and `verification/SKILL.md` still mandated `diff-scope` only, unlike `ship.md` and `code-review/SKILL.md`. | Aligned all contracts to allow matching `review-inventory` when equivalent while requiring `diff-scope --prev-sha` for delta/unmatched inputs and keeping `FULL` escalations; trimmed `verification/SKILL.md` to `3915 B` LF and added parity matrix tests (ordinary, contract, `L+` >800 LOC, reverted delta `Cargo.toml`). |
| **F12** (`src/guard/verify.rs`) | `check_case_collision` rejected case-variant siblings unconditionally even on case-sensitive filesystems, silently dropped `read_dir` entry errors via `.flatten()`, and skipped re-checking `full_log` immediately before post-exec writes. | Added `same_on_disk_entry` + `check_case_collision_with_mode` (Unicode `to_lowercase()` equality, fail-closed `read_dir`/entry/`symlink_metadata` errors other than `NotFound`), pre-exec and post-exec `full_log`/`full_receipt` checks, and cross-platform mode unit tests. |
| **F13** (`src/guard/runs.rs`, `tests/run_intelligence.rs`) | `f07_...` fixture had misaligned progress columns, inline `## Claims` bullets instead of `evidence-index.md` table rows, and a vacuous `proven_verified_outputs` JSON check; `runs.rs` duplicated `is_done_or_ready` as `producing_output` and used a denylist for contradictory output statuses. | Fixed fixture columns and `evidence-index.md` claims table covering `completed/integrated`, `completed/output_ready`, `in_progress/output_ready`, and `A`/`B`/`none` rejection; deleted redundant `producing_output`, simplified `eff_int`/`out_val`, and switched contradictory-output check to allowlist `completed | in_progress | verified`. |
| **F09-R1** (`src/guard/verify.rs`) | `check_dest_receipt_task_id` used unbounded `read_to_string` (ignoring read errors) and raw `strip_prefix("task_id=")` without rejecting missing, duplicate, whitespace-padded, malformed, symlinked, or oversized receipts, and skipped ownership rechecks on reuse-to-fresh invalidation/final publication. | Extracted canonical `parse_receipt_kv` shared with `test_verify_receipt_inner`, switched `check_dest_receipt_task_id` to bounded non-link `read_nonlink_file_checked` + `parse_receipt_kv` (rejecting symlink/dir, unreadable/invalid UTF-8, oversized, malformed, duplicate, missing/empty, and mismatched `task_id`), ran it unconditionally before `if !same_file` (**SR-01**), and rechecked before fresh-fallback invalidation, sibling `.log` write (**SR-03**), and final publication on reuse paths. |
| **F14** (`src/guard/packets.rs`) | `EvidenceDirIndex::ev_exact` checked `{tid}.verify` only, so `T1-a.verify` (`'-'` < `'.'`) beat exact `T1.receipt` during fallback lookup. | Checked exact `{tid}.verify`, then exact `{tid}.receipt`, ahead of suffix/prefix fallback while preserving explicit refs as highest priority, exact case, and the per-inspection index. |

## Retained already-efficient behavior

- `b3-audit` (`commands/b3-audit.md`, `baseline-audit.md`): already thin, strictly read-only, covers empty diffs and unchanged files, forbids artifact-creating commands, and partitions subsystems with root-cause deduplication.
- `b3-pr-resolve` (`src/pr/state.rs`, `src/pr/github.rs`): already enforces parent-only mutation ownership, metadata-first fetch snapshots, receipt-digest reuse on pre-write rechecks, and live `primary.is_resolved` checks.
- `b3-research-ship`: already caches manifest SHA-256 digests once per `run-check`, enforces `researcher != verifier`, and isolates disputed/unresolved claims.

## Static context measurements (`b3 context measure --strict`)

LF bytes measured locally on Windows before (`v2.8.0` at `7c1766c`) and after (`feat/v2.8.1-daily-command-optimization`). Runtime token counts, billed cost, and matched end-to-end host latency remain **UNKNOWN**.

| Metric | Baseline (`v2.8.0`) | After (`v2.8.1`) | Delta | Warnings |
| --- | ---: | ---: | ---: | ---: |
| `always_on_total` | `13658 B` | `13658 B` | `0 B` | `0` |
| `ship_core_load` | `9509 B` | `9651 B` | `+142 B` | `0` |
| `ship_refs_load` | `5940 B` | `5940 B` | `0 B` | `0` |
| `research_ship_core` | `9956 B` | `10038 B` | `+82 B` | `0` |
| `research_ship_refs` | `11864 B` | `11865 B` | `+1 B` | `0` |
| `standalone_rev_all` | `9083 B` | `9040 B` | `-43 B` | `0` |
| `standalone audit` | `10695 B` | `10652 B` | `-43 B` | `0` |
| `standalone review` | `4993 B` | `4950 B` | `-43 B` | `0` |
| `standalone refactor` | `5544 B` | `5661 B` | `+117 B` | `0` |
| `pr_feedback_load` | `24301 B` | `24387 B` | `+86 B` | `0` |
| `max_skill_file` | `3974 B` | `3947 B` | `-27 B` | `0` |

## Matched F10 benchmark (`run-check --json`, release binary)

Measured back-to-back on Windows NTFS comparing detached `5bd0349` (`BEFORE`) vs the F10 `EvidenceDirIndex` build (`AFTER`), 1 warmup + 5 timed runs, with `completed` tasks (`looked_up == tasks` verified). Subsequent security-review hardening (`SEC-01`–`SEC-06`) did not alter the `O(N+M)` directory-index design:

| Scenario | `tasks` / `receipts` | BEFORE (`5bd0349`) median | AFTER (HEAD) median | Delta |
| --- | ---: | ---: | ---: | ---: |
| `small_ev_dir_scan` | 5 / 5 | `829.5 ms` (`825.1–841.3`) | `810.8 ms` (`800.1–836.4`) | `-18.7 ms` (`-2.3%`) |
| `small_explicit_refs` | 5 / 5 | `827.3 ms` (`817.5–842.0`) | `806.2 ms` (`798.3–807.9`) | `-21.1 ms` (`-2.6%`) |
| `large_ev_dir_scan` | 60 / 250 | `6873.5 ms` (`6845.4–6916.4`) | `6227.8 ms` (`6146.0–6448.3`) | `-645.7 ms` (`-9.4%`) |
| `large_explicit_refs` | 60 / 250 | `6381.6 ms` (`6303.1–6408.9`) | `6419.4 ms` (`6372.5–6451.4`) | `+37.8 ms` (`+0.6%`, noise; Git-bound) |

## Limitations & unverified items

- Native Rust tests, static byte counts, F10 benchmark, and eval-contract suites ran locally on Windows.
- Linux/macOS CI runs remain unexecuted (GitHub Actions remains disabled/unchanged).
- Live Cursor, Codex, Antigravity, and Claude Code orchestration runs, native Cursor Bugbot, and billed runtime token/latency savings remain `NOT_VERIFIED` / `UNKNOWN`.
- Non-blocking review notes: `SR-02` (no directory lock guarding `evidence/` against external concurrent writers), `SR-04` (`EvidenceDirIndex` ignores `read_dir` errors via `flatten` and compares raw `run_dir` to expanded `parent`), `SR-05` (`open_nonlink_file_checked` lacks Unix `O_NOFOLLOW`/`O_NONBLOCK` and Windows file-ID match), `SR-06` (`to_lowercase()` vs NTFS `$UpCase`), `SR-08` (lowercase `.verify`/`.receipt` extension match in `EvidenceDirIndex`), and `R4` (`prefilter_reuse_candidate` keeps an inline KV parser; `test_verify_receipt_inner` re-parses canonically).
