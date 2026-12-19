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
| **F08** (`src/guard/paths.rs`, `src/guard/packets.rs`, `src/guard/verify.rs`, `src/guard/runs.rs`) | Task-ID comparisons used `eq_ignore_ascii_case`, `find_task_receipt_candidate` used direct case-insensitive FS lookups, `evaluate_task_proofs` accepted `task_id=full|batch` without checking `scope`, and `verify-run` could skip rewriting or delete sibling case-variant receipts on Windows/macOS. | Enforced exact case-sensitive task identity across write-ownership guards, directory-enumerated receipt discovery, `ReceiptSummary.scope`-verified `FULL`/`BATCH` reuse, `same_dest` task-ID matching, and `check_receipt_case_collision` fail-closed protection. |

## Retained already-efficient behavior

- `b3-audit` (`commands/b3-audit.md`, `baseline-audit.md`): already thin, strictly read-only, covers empty diffs and unchanged files, forbids artifact-creating commands, and partitions subsystems with root-cause deduplication.
- `b3-pr-resolve` (`src/pr/state.rs`, `src/pr/github.rs`): already enforces parent-only mutation ownership, metadata-first fetch snapshots, receipt-digest reuse on pre-write rechecks, and live `primary.is_resolved` checks.
- `b3-research-ship`: already caches manifest SHA-256 digests once per `run-check`, enforces `researcher != verifier`, and isolates disputed/unresolved claims.

## Static context measurements (`b3 context measure --strict`)

LF bytes measured locally on Windows before (`v2.8.0` at `7c1766c`) and after (`feat/v2.8.1-daily-command-optimization`). Runtime token counts, billed cost, and matched end-to-end host latency remain **UNKNOWN**.

| Metric | Baseline (`v2.8.0`) | After (`v2.8.1`) | Delta | Warnings |
| --- | ---: | ---: | ---: | ---: |
| `always_on_total` | `13658 B` | `13658 B` | `0 B` | `0` |
| `ship_core_load` | `9509 B` | `9626 B` | `+117 B` | `0` |
| `ship_refs_load` | `5940 B` | `5940 B` | `0 B` | `0` |
| `research_ship_core` | `9956 B` | `10038 B` | `+82 B` | `0` |
| `research_ship_refs` | `11864 B` | `11865 B` | `+1 B` | `0` |
| `standalone_rev_all` | `9083 B` | `9040 B` | `-43 B` | `0` |
| `standalone audit` | `10695 B` | `10652 B` | `-43 B` | `0` |
| `standalone review` | `4993 B` | `4950 B` | `-43 B` | `0` |
| `standalone refactor` | `5544 B` | `5661 B` | `+117 B` | `0` |
| `pr_feedback_load` | `24301 B` | `24387 B` | `+86 B` | `0` |
| `max_skill_file` | `3974 B` | `3947 B` | `-27 B` | `0` |

## Limitations & unverified items

- Native Rust tests, static byte counts, and eval-contract suites ran locally on Windows.
- Linux/macOS CI runs remain unexecuted (GitHub Actions remains disabled/unchanged).
- Live Cursor, Codex, Antigravity, and Claude Code orchestration runs, native Cursor Bugbot, and billed runtime token/latency savings remain `NOT_VERIFIED` / `UNKNOWN`.
