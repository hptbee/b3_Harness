# v2.9 Audit Backlog Remediation & Stabilization (`PR #101`)

- **Repository:** `hptbee/b3_Harness`
- **Baseline:** `origin/main` at `59dd6fc` (includes merged PR #100 `a4b17ee` and PR #99 `59dd6fc`)
- **Branch:** `fix/v2.9-audit-backlog` (Round 1 review at `9d69608`, Round 2 fixes applied on top)
- **Inputs reconciled:** Complete 55-item backlog from `PR101-audit-review.md` (47 findings from `c709302` B3 Audit + 2 hypotheses `S1–S2` + 6 deferred notes from `research/validation/v2-8-1-daily-command-optimization.md`), plus `PR101-9d69608-regressions.patch`.
- **R01–R15 (PR #99 / PR #100):** Preserved as a separate regression baseline (already fixed in merged PR #100 `a4b17ee`).

## 1. RED → GREEN Regression Evidence (`PR101-9d69608-regressions.patch`)

All 6 attached regression tests were applied cleanly on `9d69608` (`git apply --check --whitespace=error`), reproduced **RED** before Round 2 fixes, and passed **GREEN** after fixes:

| Test | RED on `9d69608` | GREEN after Round 2 |
| --- | --- | --- |
| `pr101_h01_incomplete_pass_after_reset_must_preserve_shared_blocker` | `LEDGER_GATE_PASS` (exit 0, expected 2) | **PASS** |
| `pr101_m12_reject_non_array_file_page` | `MERGE_AUTHORIZED` (exit 0, expected 1) | **PASS** |
| `pr101_m12_reject_null_row_even_with_one_valid_file` | `MERGE_AUTHORIZED` (exit 0, expected 1) | **PASS** |
| `pr101_m13_failure_without_total_must_not_pass` | `MERGE_AUTHORIZED` (exit 0, expected 1) | **PASS** |
| `pr101_m13_unnamed_failed_check_must_not_disappear` | `MERGE_AUTHORIZED` (exit 0, expected 1) | **PASS** |
| `pr101_m13_duplicate_id_cannot_substitute_for_a_missing_check` | `MERGE_AUTHORIZED` (exit 0, expected 1) | **PASS** |

## 2. Individual 55-Item Remediation Matrix

### HIGH & MEDIUM (20 items: `H01–H03`, `M01–M17`)

| ID | Disposition | Location | Evidence / Resolution / Rationale | Residual Risk & Reopen Condition |
| --- | --- | --- | --- | --- |
| `H01` | `FIXED` | `src/guard/ledger.rs:658-704`, `:2151-2160` | `sync_ledger_blockers` refuses to clear an existing blocker on empty report unless `passes_used > 0`, `!units.is_empty() && all REVIEWED`, and `cross_unit_status` is terminal (`REVIEWED` only when `L`/`XL`/`XXL` with `>1` unit; `REVIEWED`/`N_A` otherwise — `N_A` never clears required blockers). Uses `.get()` for `bugbot_snapshot_id`. Verified by `pr101_h01_*`, `pr101b_h01_cross_unit_blocker_needs_cross_unit_resolution`, and `h01_sync_ledger_blockers_*`. | Same-call `0→1` pass clears blocker on next pass (fail-closed). Reopen if a finding-level resolution receipt is required across distinct units. |
| `H02` | `FIXED` | `src/git.rs:1435-1516`, `:1549-1620` | `read_git_core_worktree(git_dir, common_dir)` reads `<common_dir>/config` for `core.worktree` and `extensions.worktreeConfig`, and ONLY reads `<git_dir>/config.worktree` when `extensions.worktreeConfig = true` (so linked worktrees read their own `<gd>/config.worktree` and never inherit `<common_dir>/config.worktree`). Supports inline `[section] key = val`. Verified by `pr101b_h02_*` (2 tests) and `pr101c_h02_*` (3 tests), all RED → GREEN. | `include` / `includeIf` directives remain unparsed in the pure-FS reader; reopen if a repo uses those to redirect `core.worktree`. |
| `H03` | `NEEDS_RUNTIME_EVIDENCE` | `src/git.rs:244`, `:632` | Native Windows gitlink mode `160000` + reserved-name path-join matrix requires dedicated fixture test beyond existing `receipt_submodule_gitlink_and_nested_repo_invariants`. | Reopen if Windows gitlink path construction accepts unsafe/invalid OS names. |
| `M01` | `DEFERRED` | `src/fs.rs:258`, `src/pr/state.rs:605` | Crash-durability (`fsync`/parent-dir sync) requires defining durability SLA and measuring sync latency across Windows/macOS/Linux before changing atomic rename helpers. | Low in normal OS operation; reopen if power-loss journal truncation is observed. |
| `M02` | `FIXED` | `src/fs.rs:1340` | Replaced `entries.flatten()` with explicit `for entry_res in entries { let Ok(entry) = entry_res else { return false; }; ... }` so mid-iteration directory errors fail closed. | Mid-iteration OS error injection not deterministically triggered on NTFS; verified statically and by `b3-reviewer`. |
| `M03` | `NEEDS_RUNTIME_EVIDENCE` | `src/fs.rs:881` | Windows drive-relative prefix (`C:foo`) before `RootDir` needs dedicated Windows regression fixture. | Reopen if drive-relative path passes normalization as absolute. |
| `M04` | `NEEDS_RUNTIME_EVIDENCE` | `src/git.rs:1266` | Drive-relative Git pointers in `.git`, `commondir`, `gitdir`, `core.worktree`, and submodules require dedicated Windows fixture matrix. | Reopen if a drive-relative pointer resolves against process CWD. |
| `M05` | `FIXED` | `src/git.rs:84-112` | `--literal-pathspecs` is now disabled only when the actual Git subcommand positional token (skipping known value-taking global options and flags, stopping at `--`) is `"grep"`. | Reopen if a new value-taking Git global flag precedes `grep`. |
| `M06` | `NEEDS_RUNTIME_EVIDENCE` | `src/guard/snapshot.rs:37`, `src/git.rs:728`, `:778`, `src/fs.rs:559` | Unborn-HEAD snapshot semantics vs case-insensitive `.b3/ship` checkpoint filtering should be verified separately per filesystem type. | Reopen if an unborn-HEAD caller fails unexpectedly or misses checkpoint exclusion. |
| `M07` | `FIXED` | `src/toml_lite.rs:454-550` | Tracks `scalar_keys` vs `seen_tables` across dotted prefixes in both directions: rejects `a = 1` followed by `[a]`/`[a.b]` AND `[a]`/`[a.b]` followed by scalar `a = 1`, while preserving implicit super-tables. Verified by `pr101b_m07_scalar_cannot_become_a_table` (RED → GREEN). | Reopen if quoted/inline table forms are introduced into `toml_lite`. |
| `M08` | `DEFERRED` | `src/fs.rs:1625` | Peak memory measurement on large files (dual buffer) requires benchmark fixture; no production OOM reported. | Reopen when large-file memory bottleneck is measured. |
| `M09` | `FIXED` | `src/guard/ledger.rs:1980-2025` | Noise-file specialist skip rationale must explicitly mention both the missing specialist name AND a matching noise file path or basename; unrelated unit rationales (e.g. doc-only unit) no longer waive specialists triggered by separate API/code noise files. Verified by `pr101c_m09_doc_only_rationale_does_not_cover_separate_api_noise` (RED → GREEN). | Reopen if structured per-noise-file waiver syntax is later standardized. |
| `M10` | `NEEDS_RUNTIME_EVIDENCE` | `src/guard/merge_policy.rs:1537`, `:1728` | Local vs GitHub post-merge verification parity (merge types, parent order, conflict resolution) needs cross-mode alignment spec. | Reopen if squash/rebase/merge-commit diverges between local and GitHub modes. |
| `M11` | `FALSE_POSITIVE` | `src/context.rs:1279` | Rust `str::trim_start_matches("./")` matches the literal `"./"` prefix repeatedly, not individual characters `'.'`/`'/'`, so `.github` and `.env` retain their leading dots. | Reopen only if a test demonstrates a leading-dot path losing its dot. |
| `M12` | `FIXED` | `src/pr/verify.rs:622-662` | Removed `flatten_pages`; `/pulls/{pr}/files` now requires outer array of page arrays of objects, unique non-empty control-char-free `filename`, `previous_filename` for `status == "renamed"`, and exact count (`fetched == changed_files`, `< 3000`). Verified by `pr101_m12_reject_non_array_file_page`, `pr101_m12_reject_null_row_even_with_one_valid_file`, and `v29_m12_m13_*`. | Mock fixtures in `pr_feedback_lifecycle.rs` and `review_convergence_acceptance.rs` updated to match `gh api --paginate --slurp` shape. |
| `M13` | `FIXED` | `src/pr/verify.rs:665-850` | `check-runs` requires non-empty pages, consistent `total_count >= 0` across all pages (`check_runs_total_mismatch`), `check_runs` array, exact `head_sha` match, non-empty `name`, positive unique `id`, and `fetched == total_count`. `commit/status` requires non-empty pages, exact `sha` match, consistent `total_count >= 0` across all pages (`commit_status_total_mismatch`), explicit `state` in `pending\|success\|failure\|error` even when `total_count == 0`, `statuses` array, non-empty unique `context`, and `fetched == total_count`. Preserves legitimate zero-status `pending` and check-run reruns. Verified by `pr101_m13_*`, `pr101b_m13_*`, `pr101c_m13_*`, and `pr101sol_successful_*`. | Reopen if a real GitHub response omits `total_count` or emits duplicate contexts on one commit. |
| `M14` | `DEFERRED` | `src/pr/state.rs:968` | Intentionally returns `PR_CONCURRENT_LOCK` with recovery hint on existing `.reclaim` file to avoid introducing an unsafe second-level reclaim-of-reclaim race without a kernel mutex. | Reopen if a cross-platform OS file-lock primitive replaces `.reclaim` lockfiles. |
| `M15` | `FIXED` | `scripts/bootstrap-b3.sh:577-616` | Wrapped `awk` in `if ! EXPECTED_SHA="$(...)"` and added `err = 1` + `if (err) exit 2` in `END` so malformed lines after the target or duplicate target entries immediately fail instead of printing `found` and proceeding. `bash -n` verified via Git Bash. | Live Bash execution of malformed-manifest fixture on Linux/macOS remains `NOT_VERIFIED` on Windows. |
| `M16` | `FIXED` | `scripts/bootstrap-b3.sh:67-73` | Normalized `\` to `/` inside `has_dotdot_segment` before matching `..|*/..|../*|*/../*`, closing mixed-separator traversal bypasses (`safe\../dst`, `safe/..\dst`). `bash -n` verified via Git Bash. | Live Bash dry-run execution of mixed-separator fixtures on Linux/macOS remains `NOT_VERIFIED`. |
| `M17` | `NEEDS_RUNTIME_EVIDENCE` | `scripts/bootstrap-b3.ps1:242`, `:351` | Empty final URI, redirect policy, and finite HTTP timeout behavior vary by PowerShell version (5.1 vs 7+). Offline environment cannot exercise live HTTP download. | Reopen on reproducible HTTP redirect/hang failure. |

### LOW (27 items: `L01–L27`)

| ID | Disposition | Location | Evidence / Resolution / Rationale | Residual Risk & Reopen Condition |
| --- | --- | --- | --- | --- |
| `L01` | `NEEDS_RUNTIME_EVIDENCE` | `src/fs.rs:356` | TOCTOU between dir check and removal depends on caller trust model (single-user workspace vs untrusted concurrent writer). | Reopen if multi-user untrusted directories are supported. |
| `L02` | `DEFERRED` | `src/fs.rs:2091` | Bounded read limit on home pointer file is minor hardening; no oversized file issue observed. | Reopen if home pointer read faces untrusted input. |
| `L03` | `FIXED` | `src/fs.rs:1117-1129` | Fixed POSIX root `"/"` / `"//"` comparison when `trim_end_matches('/')` yields empty string, preventing false non-match against `"/tmp/wt"`. | Covered by `b3-reviewer` pass; add dedicated unit test if caller passes `"/"`. |
| `L04` | `DEFERRED` | `src/fs.rs:712` | UTC calendar validity depends on caller contract; existing callers generate ISO-8601 UTC deterministically. | Reopen if external timestamps are accepted directly. |
| `L05` | `DEFERRED` | `src/process.rs:863` | Checked arithmetic for internal deadline addition is minor hardening; R13 duration parsing tests already pass. | Reopen if overflow is reachable via CLI timeout flag. |
| `L06` | `NEEDS_RUNTIME_EVIDENCE` | `src/process.rs:519` | Unix child-process cleanup outside Linux/macOS is outside primary supported target matrix. | Reopen if BSD/other Unix targets are added. |
| `L07` | `DEFERRED` | `src/json.rs:481` | Strict parser depth limit exists; multi-BOM/Unicode whitespace/byte cap hardening deferred to avoid parser churn. | Reopen if strict JSON boundary receives untrusted oversized input. |
| `L08` | `NEEDS_RUNTIME_EVIDENCE` | `src/cli.rs:666`, `:966` | Distinguishing omitted `--escalations` from `--escalations 0` needs CLI contract verification across sync/guard callers. | Reopen if `--escalations 0` is silently ignored. |
| `L09` | `FIXED` | `src/guard/merge_policy.rs:3116-3131` | Now requires `git remote get-url --all --push` to succeed (`exit_code == 0`) and return at least one non-empty push URL matching normalized fetch URL; fails closed with `missing_push_url` otherwise. | Covered by `merge_policy_security` (19/19). |
| `L10` | `FIXED` | `src/guard/worktree.rs:53-105`, `:311-335`, `:486-502` | Switched to `git worktree list --porcelain -z` with NUL-delimited parsing AND added individual `rev-parse` fallback stripping only a single trailing EOL when `rev-parse` line count exceeds expected (paths containing embedded newlines on Linux). | Linux newline-path runtime test (`#[cfg(unix)]`) is `NOT_VERIFIED` on Windows NTFS (`\n` invalid filename char). |
| `L11` | `DEFERRED` | `src/guard/evidence.rs:79`, `src/guard/ledger.rs:1138` | Manifest/ledger size caps and duplicate-header checks are minor hardening; duplicate file entries are already rejected. | Reopen if oversized or duplicate-header ledgers are observed. |
| `L12` | `NEEDS_RUNTIME_EVIDENCE` | `src/guard/wave.rs:734` | Needs end-to-end check of write permission when a file is simultaneously dirty and protected. | Reopen if protected dirty file is overwritten. |
| `L13` | `DEFERRED` | `src/guard/cache.rs:1151` | Dead/unused `head_changed` label cleanup vs `head_diverged`/`graph_index_stale`; cosmetic only. | Reopen during cache cleanup pass. |
| `L14` | `FIXED` | `src/pr/gh_exec.rs:416-425` | Uses `out.timed_out` flag instead of `out.exit_code == 124` to distinguish runner timeouts from a child legitimately exiting with 124. | Verified by `b3-reviewer` and `pr_feedback_lifecycle` suite. |
| `L15` | `DEFERRED` | `src/adapters/sync.rs:299`, `adapters/cursor/README.md:37` | Unifying `--force` root-link replacement contract across adapters preserves Cursor's documented takeover behavior. | Reopen when adapter force semantics are redesigned. |
| `L16` | `NEEDS_RUNTIME_EVIDENCE` | `src/pr/state.rs:509`, `:519` | `exists()` check after path validation has minimal practical race risk on single-user local state dir. | Reopen if concurrent deletion triggers unhandled error. |
| `L17` | `NEEDS_RUNTIME_EVIDENCE` | `src/hook/dispatch.rs:1163` | Case-variant environment variable names on Windows hook hosts require live host verification. | Reopen if Windows hook misses case-variant env var. |
| `L18` | `FIXED` | `src/adapters/antigravity.rs:1325-1340`, `:1468` | Aligned dry-run and apply link-target checks: active skills require existing target (`allow_missing=false`), while retired manifest skills (`desired.is_none()`) match the recorded manifest target with `allow_missing=true` so retired links prune cleanly without touching user links. Verified by `pr101c_l18_antigravity_update_prunes_only_retired_owned_skill_link` (RED → GREEN). | Covered by `adapters_and_hosts` (31/31) and `b3-reviewer` pass. |
| `L19` | `FIXED` | `docs/ci-architecture.md:29`, `scripts/README.md:19` | Corrected CI Mermaid diagram so `CITrig --> Verify` runs in parallel with `fast-gate` (matching `.github/workflows/ci.yml`), updated suite count to `13`, and added `review_convergence_acceptance` to `scripts/README.md`. | Doc-only change; verified against `.github/workflows/ci.yml` and `tests/`. |
| `L20` | `FIXED` | `docs/ci-architecture.md:37,41` | Moved `bootstrap-b3.ps1 --dry-run` smoke annotation to `build (windows-latest)` and kept `bootstrap-b3.sh --dry-run` on `package` matching `release.yml`. | Doc-only change. |
| `L21` | `NEEDS_RUNTIME_EVIDENCE` | `scripts/bootstrap-b3.ps1:611` | Rollback when moving `.prev` fails after binary swap requires fault-injection fixture test. | Reopen if failed swap leaves unrecoverable install dir. |
| `L22` | `NEEDS_RUNTIME_EVIDENCE` | `scripts/bootstrap-b3.ps1:629` | Concurrent `pwsh` lock release race on Unix cannot be tested on Windows without Unix `pwsh`. | Reopen if concurrent Unix `pwsh` installs collide. |
| `L23` | `DEFERRED` | `scripts/ci-preflight.sh:179` | Keeping parent temp dir and creating child worktree is minor hardening. | Reopen if temp dir collision occurs. |
| `L24` | `FIXED` | `scripts/ci-preflight.ps1:70-90` | Parses `version = "..."` strictly inside the `[package]` section of `Cargo.toml`. PowerShell parser verified (`0` errors). | Add fixture with earlier `version` in another table if extended. |
| `L25` | `FIXED` | `scripts/ci-preflight.sh:102-105` | Added explicit `BASH_VERSINFO[0] < 4` check before `declare -A kv=()`. `bash -n` verified via Git Bash. | Live Bash 3.2 execution not available on Windows. |
| `L26` | `DEFERRED` | `scripts/bootstrap-b3.sh:208`, `:382` | Temp file cleanup on interrupted rollback and whitespace-only tokens are minor cleanup items. | Reopen if interrupted rollback leaks temp files. |
| `L27` | `FIXED` | `docs/roadmap.md:96` | Clarified "through v2.5" baseline note to reference subsequent v2.6–v2.8.1 releases tracked in `CHANGELOG.md`. | Doc-only change. |

### Hypotheses & v2.8.1 Deferred Notes (8 items: `S1–S2`, `SR-02`, `SR-04`, `SR-05`, `SR-06`, `SR-08`, `R4`)

| ID | Disposition | Location | Evidence / Resolution / Rationale | Residual Risk & Reopen Condition |
| --- | --- | --- | --- | --- |
| `S1` | `FALSE_POSITIVE` | `src/context.rs:1379` | Hypothesis only: current cache callers pass repo root; no caller passes a subdirectory to corrupt fingerprints. | Reopen if a caller passes a subdirectory. |
| `S2` | `FALSE_POSITIVE` | `src/hook/dispatch.rs:463` | Hypothesis only: ancestor and reverse-link checks are already in place; no nested-link bypass demonstrated. | Reopen with a concrete native repro fixture. |
| `SR-02` | `DEFERRED` | `src/guard/verify.rs:5210`, `:5262` | Multi-process concurrent evidence write isolation is deferred outside minimal v2.9 stabilization scope. | Reopen if parallel receipt/log writes collide. |
| `SR-04` | `FIXED` | `src/guard/packets.rs:25-155` | Added `expand_windows_long_existing_prefix` in `path_matches_exact_case` AND replaced silent `.flatten()` / `Err(_) => empty` with explicit `ev_incomplete` tracking and fail-closed `return false` on any `read_dir` or entry error. Verified by `sr04_sr08_case_insensitive_receipt_extension_and_exact_case_parent_match` and `b3-reviewer` pass. | Mid-iteration OS error injection remains untested natively on NTFS. |
| `SR-05` | `DEFERRED` | `src/guard/paths.rs:1128` | Pre/post-open file identity verification depends on OS-specific handle APIs; deferred outside minimal stabilization scope. | Reopen if swap-during-read issue is demonstrated. |
| `SR-06` | `DEFERRED` | `src/guard/verify.rs:4572` | Unicode `to_lowercase` vs NTFS case-folding rules deferred; ASCII task IDs unaffected. | Reopen if non-ASCII task/path collision occurs on NTFS. |
| `SR-08` | `FIXED` | `src/guard/packets.rs:53`, `:110` | Uses `to_ascii_lowercase()` for `.verify`/`.receipt` extension matching while preserving exact-case task filenames. Verified by `sr04_sr08_case_insensitive_receipt_extension_and_exact_case_parent_match`. | None identified. |
| `R4` | `FIXED` | `src/guard/verify.rs:3927` | `prefilter_reuse_candidate` now reuses canonical `parse_receipt_kv(&raw_text).ok()?` instead of duplicating inline KV parsing. | Covered by `guard_security_and_behavior` (42/42) and `native_core_behaviors` (33/33). |

## 3. Summary Counts (55 Total Items)

- **`FIXED`:** 23 (`H01`, `H02`, `M02`, `M05`, `M07`, `M09`, `M12`, `M13`, `M15`, `M16`, `L03`, `L09`, `L10`, `L14`, `L18`, `L19`, `L20`, `L24`, `L25`, `L27`, `SR-04`, `SR-08`, `R4`).
- **`FALSE_POSITIVE`:** 3 (`M11`, `S1`, `S2`).
- **`NEEDS_RUNTIME_EVIDENCE`:** 14 (`H03`, `M03`, `M04`, `M06`, `M10`, `M17`, `L01`, `L06`, `L08`, `L12`, `L16`, `L17`, `L21`, `L22`).
- **`DEFERRED`:** 15 (`M01`, `M08`, `M14`, `L02`, `L04`, `L05`, `L07`, `L11`, `L13`, `L15`, `L23`, `L26`, `SR-02`, `SR-05`, `SR-06`).
- Check total: `23 + 3 + 14 + 15 = 55` items (zero grouped `BLOCKED_MISSING_INPUT` entries).

## 4. Consolidated Review Findings (`#1–#15`, tracked separately — not double-counted in the 55-item matrix)

- **Round 4 baseline:** `cec43a0` + `PR101-cec43a0-combined.patch` (19/19 Windows-runnable RED → GREEN; 1 `#[cfg(unix)]` Linux test `NOT_VERIFIED`).
- **Round 5 baseline:** `df87e37` + `PR101-df87e37-combined.patch` (10/10 Windows-runnable RED → GREEN; 3 `#[cfg(target_os = "linux")]` tests `NOT_VERIFIED` on Windows).
- **Round 6 baseline:** `0558ea3` + `PR101-0558ea3-regressions.patch` (4/4 Windows-runnable RED → GREEN; 3 `#[cfg(target_os = "linux")]` tests `NOT_VERIFIED` on Windows).
- **Round 7 baseline:** `9f50787` + Round 7 review regressions (`pr101r7_*`: 3/3 Windows-runnable PASS, 2/2 RED → GREEN before fixing; 2 `#[cfg(target_os = "linux")]` tests `NOT_VERIFIED` on Windows).

| # | Source / Overlap | Disposition | Resolution & Files | Verification |
| --- | --- | --- | --- | --- |
| `1` | `A1 · B1` (HIGH) | `FIXED` | Fixed-point transitive proof revocation in `src/guard/runs.rs` reuses canonical `compute_graph` (research stages `C`/`E`, cross-unit `depends_on_claims`, claim-level proofs, shared `output_ready`, excluding `WAITING_ORDER`). | `pr101sol_*_blocks_grandchild` (3/3), `pr101r5_{valid_claim_proof,shared_output_ready,unit_completion_at_c,implicit_claim_edge}*` (4/4), `s41_*` (PASS) |
| `2` | `A6` | `FIXED` | Required exact `head_sha`/`sha` match (rejecting missing/empty/null/mismatched) in `src/pr/verify.rs`. | `pr101sol_successful_{check,status}_requires_matching_*` (PASS) |
| `3` | `B2 · M13` (overlaps `M13`) | `FIXED` | Rejected contradictory `total_count` across pages (`check_runs_total_mismatch`, `commit_status_total_mismatch`) in `src/pr/verify.rs`. | `pr101c_m13_*` (2/2 PASS) |
| `4` | `A5 · B9 · H02` (overlaps `H02`) | `FIXED` | Hardened `parse_git_config_bool` in `src/git.rs` to match Git signed 32-bit `int` bounds (`-2147483648..=2147483647` after `k`/`m`/`g` scaling) and reject repeated signs (`++1`, `--1`, `+-1`, `0x+1`, `0+1`) and out-of-range values (`2g`, `2147483648`, `-2147483649`, `0x80000000`) with fail-closed `None` while preserving zero-Git resolution. | `pr101b_h02_*` (2/2), `pr101c_h02_*` (3/3), `pr101r5_*_git_boolean_*` (2/2), `pr101r6_*` (2/2), `pr101r7_git_boolean_rejects_out_of_range_and_repeated_signs` (RED → GREEN) PASS |
| `5` | `B4` | `FIXED` | Restricted `OrphanedOrMissing` `cleanup_candidate` to `!entry.exists \|\| entry.prunable` in `src/guard/worktree.rs`. | `pr101sol_failed_status_must_not_recommend_cleanup` (PASS) |
| `6` | `L10` (overlaps `L10`) | `FIXED` (`NOT_VERIFIED` on Linux) | Added `normalize_logical_path_exact` (`src/fs.rs`), wired `resolve_safe_worktree_identity` (`src/guard/worktree.rs`) and `split_peer_roots_exact` so `check-worktree` (`--repo-root`, `--expected-root`, `--peer-roots`) AND sibling callers (`src/guard/mechanical.rs` `--worker-roots`, `src/guard/runs.rs` `run_dispatch`/`parse_accept_result_spec`/`validate_safe_repo_worker_root`) preserve leading/trailing whitespace and Unix `\` without collapsing to sibling checkouts. | `pr101r7_exact_peer_and_logical_path_preserve_trailing_space` PASS, `guard::worktree` & `state_home_worktrees` PASS, `b3-reviewer` PASS; Linux `#[cfg(unix)]`/`#[cfg(target_os = "linux")]` trailing-whitespace/backslash/newline tests (`pr101r6_*`, `pr101r7_check_worktree_rejects_sibling_sha_for_trailing_space_root`) `NOT_VERIFIED` on Windows NTFS |
| `7` | `B3` | `FIXED` | Refused omitted `--task-id` when targeting a task-owned receipt/log inside a registered run in `src/guard/verify.rs` before creating receipt or log. | `pr101sol_assigned_worker_must_not_publish_unknown_owner` (PASS) |
| `8` | `A2 · B5` | `FIXED` (`NOT_VERIFIED` on Linux `chmod 0444/0000`) | Added `try_no_reparse_segments` (`src/fs.rs`) and propagated target-segment `io::Error` (`EACCES`/`PermissionDenied`) through `try_is_b3_owned_link` (`src/adapters/common.rs`) into `src/adapters/product.rs` relocation preflight so unreadable previous-home targets abort before writing `.b3/home` or creating links. | `pr101sol_codex_relocation_cannot_strand_claude` PASS, `b3-reviewer` PASS; Linux `chmod 0000`/`0444` tests (`pr101r6_*`, `pr101r7_relocation_blocks_when_prev_home_target_is_unreadable`) `NOT_VERIFIED` on Windows |
| `9` | `A3` | `FIXED` | Enforced deterministic canonical B3 skill ownership in `src/adapters/product.rs`: requires exact canonical depth (`skills/<cat>/<name>` or `adapters/command-skills/<name>`), matching leaf name, `SKILL.md` presence when target exists, and normalized forward-slash/uncollapsed-`..` path matching (`F1`/`R7-1`). | `pr101sol_product_refresh_preserves_user_link_into_home`, `pr101r5_product_preserves_personal_alias_to_installed_skill`, `pr101r6_product_preserves_unmanaged_same_leaf_reference_link` (3/3 PASS) |
| `10` | `B8 · L18` (overlaps `L18`) | `FIXED` | Matched old manifest link target with `allow_missing=true` for both retired AND moved skills in `src/adapters/antigravity.rs` while protecting user-modified links and verifying active targets. | `pr101c_l18_antigravity_update_prunes_only_retired_owned_skill_link`, `pr101r5_antigravity_relinks_manifest_skill_moved_between_categories` (2/2 PASS) |
| `11` | `A4 · B6` | `FIXED` | Added `check_project_config_not_git_tracked` before dry-run/write for `--scope project` in `src/config.rs`. | `pr101sol_project_set_refuses_tracked{_but_missing,}_config` (2/2 PASS) |
| `12` | `B7` | `FIXED` (`NOT_VERIFIED` on Linux Bash) | Activated staged binary before publishing `.prev`, restored active binary on `.prev` failure, and on double-fault (both backup and restore fail) preserved temp backup path and reported it without claiming restore in `scripts/bootstrap-b3.{sh,ps1}`. | `pr101sol_failed_publication_preserves_active_and_previous_versions` (Windows PASS), `bash -n` & PS1 AST PASS; Linux Bash fault/double-fault tests `NOT_VERIFIED` on Windows |
| `13` | `B10` | `FIXED` | Scoped `eval_contracts` CI shard check to `os: windows-latest`, stripped YAML `#` comments, stopped at Cargo `--`, and required exact `--test <stem>` and `--lib` tokens in `tests/eval_contracts.rs`. | `ci_workflow_verify_shards_cover_all_integration_test_targets` (PASS, including comment/`--` negative controls) |
| `14` | `M09` (overlaps `M09`) | `FIXED` | Separated case-insensitive specialist name match from exact case-sensitive Git path token matching in `src/guard/ledger.rs` (`contains_exact_path`), using explicit prose/quoting delimiters so `@` (e.g. `packages/@scope/api/bundle.min.js`) and case variants (`Alpha` vs `alpha`) never cross-waive distinct Git paths. | `pr101c_m09_*`, `pr101r5_*`, `pr101r6_*`, `pr101r7_skip_does_not_waive_scoped_at_prefix_or_case_variant` (RED → GREEN) PASS |
| `15` | `B11` | `FIXED` | Executed complete verification suite on clean code commit `cc659221e5edf1308e7f46f8d305a330cde1e596` (`WT_STATUS=CLEAN`, 546 unique tests passed, 0 failed) with independent `b3-reviewer` `NO_BLOCKING_FINDINGS` (`PASS`). | Exact executed logs recorded in Section 5 |

## 5. Verification Evidence

- **Platform:** Windows (`win32`, PowerShell 5.1, single clean worktree `D:/Project/b3_Harness` on `fix/v2.9-audit-backlog`, zero concurrent writers)
- **Full-suite verified clean code commit:** `cc659221e5edf1308e7f46f8d305a330cde1e596` (`git status --porcelain` empty, `WT_STATUS=CLEAN`)

| Command / Check | Verified SHA | Result | Notes |
| --- | --- | --- | --- |
| `PR101-9d69608-regressions.patch` | `cc65922` | **6/6 RED → 6/6 GREEN** | Preserved & passing in full suite |
| `PR101-6df4508-regressions.patch` | `cc65922` | **7/9 RED → 9/9 GREEN** | Preserved & passing in full suite |
| `PR101-cec43a0-combined.patch` | `cc65922` | **19/19 RED → 19/19 GREEN** | 1 Linux `#[cfg(unix)]` test `NOT_VERIFIED` on Windows |
| `PR101-df87e37-combined.patch` | `cc65922` | **10/10 RED → 10/10 GREEN** | 3 Linux-only `#[cfg(target_os = "linux")]` tests `NOT_VERIFIED` on Windows |
| `PR101-0558ea3-regressions.patch` | `cc65922` | **4/4 RED → 4/4 GREEN** | 3 Linux-only `#[cfg(target_os = "linux")]` tests `NOT_VERIFIED` on Windows |
| Round 7 `pr101r7_*` regressions (`#04`, `#06`, `#08`, `#14`) | `cc65922` | **3/3 Windows PASS** (2/2 RED → GREEN) | 2 Linux-only `#[cfg(target_os = "linux")]` tests `NOT_VERIFIED` on Windows (no Linux Rust toolchain / WSL distro installed) |
| `cargo fmt --all -- --check` | `cc65922` | **PASS** | Clean |
| `cargo clippy --locked --all-targets -- -D warnings` | `cc65922` | **PASS** | Zero warnings (MSRV 1.75.0 clean) |
| `cargo build --release --locked` | `cc65922` | **PASS** | Release binary built cleanly |
| `.\target\release\b3.exe context measure --strict` | `cc65922` | **PASS** | `always_on_total: 13658 B (~3415 tok)`, `warnings: 0` |
| `cargo test --locked --no-fail-fast` (`RUST_TEST_THREADS=4`) | `cc65922` | **PASS** | **546 unique tests passed**, 0 failed, 0 ignored (`+3` vs Round 6's 543): `lib` 174, `adapters_and_hosts` 34, `bootstrap_lifecycle` 14, `config_and_routing` 24, `eval_contracts` 22, `guard_security_and_behavior` 42, `hook_integration` 25, `merge_policy_security` 28, `native_core_behaviors` 33, `plan_intelligence` 8, `pr_feedback_lifecycle` 29, `review_convergence_acceptance` 27, `run_intelligence` 68, `state_home_worktrees` 18 |
| Independent `b3-reviewer` (Round 7 `9f50787..cc65922`) | `cc65922` | **PASS** | Caught sibling callers `F1` (`mechanical.rs`), `F2`/`F2a`/`F2b` (`runs.rs`), and `N1`; all resolved and confirmed `NO_BLOCKING_FINDINGS` |
| Linux (`#[cfg(unix)]`/`#[cfg(target_os = "linux")]` tests for `#6`, `#8`, `#12`) / macOS / Live Cursor & Bugbot | — | `NOT_VERIFIED` | Offline Windows environment (WSL has only `docker-desktop`, no Linux Rust toolchain) |

## 6. Readiness for Post-Remediation `/b3-audit`

- All **4 reopened blockers** (`H01`, `M13`, `M12`, `SR-04`) and **all 6 attached regression tests** are resolved and GREEN.
- All **55 audit items** are individually reconciled with explicit disposition, code location, rationale, residual risk, and reopen condition.
- Ready to merge after human review, then run post-remediation `/b3-audit` (or execute the remaining Windows/Unix `NEEDS_RUNTIME_EVIDENCE` matrix items first if desired).
