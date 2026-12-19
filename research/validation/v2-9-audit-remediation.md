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
| `H02` | `FIXED` | `src/git.rs:1435-1494`, `src/guard/precommit.rs:114` | `read_git_core_worktree` now reads both `<git_dir>/config` and `<git_dir>/config.worktree` (override) and scans inline `[core] worktree = ...` assignments on the header line. Verified by `pr101b_h02_inline_core_worktree` and `pr101b_h02_per_worktree_config` (RED → GREEN). | `include` / `includeIf` directives remain unparsed in the pure-FS reader; reopen if a repo uses those to redirect `core.worktree`. |
| `H03` | `NEEDS_RUNTIME_EVIDENCE` | `src/git.rs:244`, `:632` | Native Windows gitlink mode `160000` + reserved-name path-join matrix requires dedicated fixture test beyond existing `receipt_submodule_gitlink_and_nested_repo_invariants`. | Reopen if Windows gitlink path construction accepts unsafe/invalid OS names. |
| `M01` | `DEFERRED` | `src/fs.rs:258`, `src/pr/state.rs:605` | Crash-durability (`fsync`/parent-dir sync) requires defining durability SLA and measuring sync latency across Windows/macOS/Linux before changing atomic rename helpers. | Low in normal OS operation; reopen if power-loss journal truncation is observed. |
| `M02` | `FIXED` | `src/fs.rs:1340` | Replaced `entries.flatten()` with explicit `for entry_res in entries { let Ok(entry) = entry_res else { return false; }; ... }` so mid-iteration directory errors fail closed. | Mid-iteration OS error injection not deterministically triggered on NTFS; verified statically and by `b3-reviewer`. |
| `M03` | `NEEDS_RUNTIME_EVIDENCE` | `src/fs.rs:881` | Windows drive-relative prefix (`C:foo`) before `RootDir` needs dedicated Windows regression fixture. | Reopen if drive-relative path passes normalization as absolute. |
| `M04` | `NEEDS_RUNTIME_EVIDENCE` | `src/git.rs:1266` | Drive-relative Git pointers in `.git`, `commondir`, `gitdir`, `core.worktree`, and submodules require dedicated Windows fixture matrix. | Reopen if a drive-relative pointer resolves against process CWD. |
| `M05` | `FIXED` | `src/git.rs:84-112` | `--literal-pathspecs` is now disabled only when the actual Git subcommand positional token (skipping known value-taking global options and flags, stopping at `--`) is `"grep"`. | Reopen if a new value-taking Git global flag precedes `grep`. |
| `M06` | `NEEDS_RUNTIME_EVIDENCE` | `src/guard/snapshot.rs:37`, `src/git.rs:728`, `:778`, `src/fs.rs:559` | Unborn-HEAD snapshot semantics vs case-insensitive `.b3/ship` checkpoint filtering should be verified separately per filesystem type. | Reopen if an unborn-HEAD caller fails unexpectedly or misses checkpoint exclusion. |
| `M07` | `FIXED` | `src/toml_lite.rs:454-550` | Tracks `scalar_keys` vs `seen_tables` across dotted prefixes in both directions: rejects `a = 1` followed by `[a]`/`[a.b]` AND `[a]`/`[a.b]` followed by scalar `a = 1`, while preserving implicit super-tables. Verified by `pr101b_m07_scalar_cannot_become_a_table` (RED → GREEN). | Reopen if quoted/inline table forms are introduced into `toml_lite`. |
| `M08` | `DEFERRED` | `src/fs.rs:1625` | Peak memory measurement on large files (dual buffer) requires benchmark fixture; no production OOM reported. | Reopen when large-file memory bottleneck is measured. |
| `M09` | `DEFERRED` | `src/guard/ledger.rs:1976` | Binding noise-file specialist skip rationale to exact file scope/specialist rather than any unit's rationale requires deciding the ledger schema convention for noise skips. | Reopen with explicit noise-rationale format decision. |
| `M10` | `NEEDS_RUNTIME_EVIDENCE` | `src/guard/merge_policy.rs:1537`, `:1728` | Local vs GitHub post-merge verification parity (merge types, parent order, conflict resolution) needs cross-mode alignment spec. | Reopen if squash/rebase/merge-commit diverges between local and GitHub modes. |
| `M11` | `FALSE_POSITIVE` | `src/context.rs:1279` | Rust `str::trim_start_matches("./")` matches the literal `"./"` prefix repeatedly, not individual characters `'.'`/`'/'`, so `.github` and `.env` retain their leading dots. | Reopen only if a test demonstrates a leading-dot path losing its dot. |
| `M12` | `FIXED` | `src/pr/verify.rs:622-662` | Removed `flatten_pages`; `/pulls/{pr}/files` now requires outer array of page arrays of objects, unique non-empty control-char-free `filename`, `previous_filename` for `status == "renamed"`, and exact count (`fetched == changed_files`, `< 3000`). Verified by `pr101_m12_reject_non_array_file_page`, `pr101_m12_reject_null_row_even_with_one_valid_file`, and `v29_m12_m13_*`. | Mock fixtures in `pr_feedback_lifecycle.rs` and `review_convergence_acceptance.rs` updated to match `gh api --paginate --slurp` shape. |
| `M13` | `FIXED` | `src/pr/verify.rs:665-850` | `check-runs` requires non-empty pages, `total_count >= 0`, `check_runs` array, non-empty `name`, positive unique `id`, and `fetched == total_count`. `commit/status` requires non-empty pages, `total_count >= 0`, explicit `state` in `pending\|success\|failure\|error` even when `total_count == 0`, `statuses` array, non-empty unique `context`, and `fetched == total_count`. Preserves legitimate zero-status `pending` and check-run reruns. Verified by all `pr101_m13_*`, all 5 `pr101b_m13_*`, and `v29_m12_m13_*`. | Reopen if a real GitHub response omits `total_count` or emits duplicate contexts on one commit. |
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
| `L10` | `FIXED` | `src/guard/worktree.rs:311-335`, `:486-502` | Switched to `git worktree list --porcelain -z` with NUL-delimited parsing (retaining newline fallback only when stdout has no `\0`). | Dedicated Linux newline-path fixture not executed on Windows host. |
| `L11` | `DEFERRED` | `src/guard/evidence.rs:79`, `src/guard/ledger.rs:1138` | Manifest/ledger size caps and duplicate-header checks are minor hardening; duplicate file entries are already rejected. | Reopen if oversized or duplicate-header ledgers are observed. |
| `L12` | `NEEDS_RUNTIME_EVIDENCE` | `src/guard/wave.rs:734` | Needs end-to-end check of write permission when a file is simultaneously dirty and protected. | Reopen if protected dirty file is overwritten. |
| `L13` | `DEFERRED` | `src/guard/cache.rs:1151` | Dead/unused `head_changed` label cleanup vs `head_diverged`/`graph_index_stale`; cosmetic only. | Reopen during cache cleanup pass. |
| `L14` | `FIXED` | `src/pr/gh_exec.rs:416-425` | Uses `out.timed_out` flag instead of `out.exit_code == 124` to distinguish runner timeouts from a child legitimately exiting with 124. | Verified by `b3-reviewer` and `pr_feedback_lifecycle` suite. |
| `L15` | `DEFERRED` | `src/adapters/sync.rs:299`, `adapters/cursor/README.md:37` | Unifying `--force` root-link replacement contract across adapters preserves Cursor's documented takeover behavior. | Reopen when adapter force semantics are redesigned. |
| `L16` | `NEEDS_RUNTIME_EVIDENCE` | `src/pr/state.rs:509`, `:519` | `exists()` check after path validation has minimal practical race risk on single-user local state dir. | Reopen if concurrent deletion triggers unhandled error. |
| `L17` | `NEEDS_RUNTIME_EVIDENCE` | `src/hook/dispatch.rs:1163` | Case-variant environment variable names on Windows hook hosts require live host verification. | Reopen if Windows hook misses case-variant env var. |
| `L18` | `FIXED` | `src/adapters/antigravity.rs:1326,1328,1468` | Aligned dry-run and apply link-target checks by passing `false` (require target exists) in dry-run `test_link_target` calls before writing metadata. | Covered by `adapters_and_hosts` (28/28) and `b3-reviewer` pass. |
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

- **`FIXED`:** 22 (`H01`, `H02`, `M02`, `M05`, `M07`, `M12`, `M13`, `M15`, `M16`, `L03`, `L09`, `L10`, `L14`, `L18`, `L19`, `L20`, `L24`, `L25`, `L27`, `SR-04`, `SR-08`, `R4`).
- **`FALSE_POSITIVE`:** 3 (`M11`, `S1`, `S2`).
- **`NEEDS_RUNTIME_EVIDENCE`:** 14 (`H03`, `M03`, `M04`, `M06`, `M10`, `M17`, `L01`, `L06`, `L08`, `L12`, `L16`, `L17`, `L21`, `L22`).
- **`DEFERRED`:** 16 (`M01`, `M08`, `M09`, `M14`, `L02`, `L04`, `L05`, `L07`, `L11`, `L13`, `L15`, `L23`, `L26`, `SR-02`, `SR-05`, `SR-06`).
- Check total: `22 + 3 + 14 + 16 = 55` items (zero grouped `BLOCKED_MISSING_INPUT` entries).

## 4. Verification Evidence

Executed on Windows (`win32`) against `fix/v2.9-audit-backlog`:

| Check | Result | Notes |
| --- | --- | --- |
| `PR101-9d69608-regressions.patch` | **6/6 RED → 6/6 GREEN** | All 6 regression tests reproduced failure before fix and pass after fix |
| `PR101-6df4508-regressions.patch` | **7/9 RED → 9/9 GREEN** | 7 reproduced RED on `6df4508`, 2 already green from `6df4508`; all 9 pass after Round 3 |
| `cargo fmt --all -- --check` | **PASS** | Clean |
| `cargo clippy --locked --all-targets -- -D warnings` | **PASS** | Zero warnings |
| `cargo build --release --locked` | **PASS** | Release binary built cleanly |
| `.\target\release\b3.exe context measure --strict` | **PASS** | `always_on_total: 13658 B (~3415 tok)`, `warnings: 0` |
| `scripts/ci-preflight.ps1` PowerShell AST parse | **PASS** | `0` parse errors |
| `scripts/bootstrap-b3.sh`, `scripts/ci-preflight.sh` (`bash -n` via Git Bash) | **PASS** | Exit `0` |
| Independent `b3-reviewer` (Round 3 delta) | **PASS** | `NO_BLOCKING_FINDINGS` |
| `cargo test --locked` | **PASS** | **511 unique tests passed**, 0 failed, 0 ignored (`+9` vs Round 2's 502) |
| Live Cursor / Codex / Linux / macOS / HTTP download checks | `NOT_VERIFIED` | Offline Windows environment |

## 5. Readiness for Post-Remediation `/b3-audit`

- All **4 reopened blockers** (`H01`, `M13`, `M12`, `SR-04`) and **all 6 attached regression tests** are resolved and GREEN.
- All **55 audit items** are individually reconciled with explicit disposition, code location, rationale, residual risk, and reopen condition.
- Ready to merge after human review, then run post-remediation `/b3-audit` (or execute the remaining Windows/Unix `NEEDS_RUNTIME_EVIDENCE` matrix items first if desired).
