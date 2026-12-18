# Changelog

All notable changes to **B3 Harness** are documented in this file.
Verification scope follows B3 honesty rules: deterministic native CLI/test suites are executed locally and in CI; live IDE hook/slash discovery and billed token telemetry remain `NOT_VERIFIED` / `UNKNOWN` unless explicitly cited.

## [2.5.0] — Simplification, Optimization & Cleanup (`2026-12-18`)

Simplifies everyday command/workflow execution paths, aligns verification scope with actual change impact, hardens unchanged-code unmasking and unchanged-target reuse in the review loop, and removes duplicated coordination resolution without adding commands, agents, hooks, Cargo dependencies, or always-on bytes (`always_on_total` stays `13,779 B`, `0` warnings). Live Cursor execution (`LIVE_CURSOR_NOT_VERIFIED`), GitHub Actions CI (quota-disabled), and runtime token/latency telemetry (`UNKNOWN`) remain outside local offline verification.

- **Verification scope accuracy (`src/guard/scope.rs`, `src/guard/verify.rs`, `tests/native_core_behaviors.rs`):**
  - Added `is_behavioral_instruction_path` and `is_ordinary_doc_or_asset_path` in `recommend_verify_scope_with_delta`: ordinary docs/assets remain `scoped` (`docs_or_tests_only`) across the `800`/`801`-line boundary (`M` and `L`), while 1-line edits to behavioral harness/reviewer instructions (`AGENTS.md`, `rules/*.md`, `commands/*.md`, `agents/*.md`, `workflows/*.md`, `review-loop/*.md`, `skills/**/*.md`, `.cursor/rules/*.mdc`) escalate to `full` (`instruction_contract_change`).
  - Added `.github/workflows/*.{yml,yaml}` to `is_dependency_or_config_manifest` and `manifest_git_pathspecs` so mandatory CI workflow changes always trigger `full` verification (`manifest_or_config_change`) and invalidate stale receipts.
- **Review-loop optimization (`review-loop/{convergence,strategy}.md`, `agents/b3-reviewer.md`, `tests/review_convergence_acceptance.rs`):**
  - Clarified targeted read-only inspection of unchanged callers/invariants when an earlier fix unmasks a pre-existing defect (`Origin=preexisting_before_pr`, `Discovery=unmasked_by_prior_fix`, distinct from `introduced_by_fix`) without unbounded full-repo audits, and reinforced zero redundant reviews of unchanged verified targets while preserving optional Bugbot (`off`/`auto`/`required`).
- **Guidance simplification & XS/S low-risk fast-path (`workflows/{ship,feature-implementation}.md`, `skills/engineering/problem-solving/SKILL.md`, `commands/b3-{implement,ship,review,review-loop,verify}.md`, `adapters/command-skills/b3-{implement,ship,review,review-loop,verify}/SKILL.md`):**
  - Added explicit `XS`/`S` low-risk single-file fast-path guidance skipping heavy reference loads when unneeded, and deduplicated repeated `B3_HOME`/routing/boilerplate text (`ship_core_load`: `10,562 B -> 8,174 B`, `ship.md`: `9,467 B -> 7,295 B`, `standalone_rev_all`: `9,277 B -> 8,900 B`, `review_loop_op`: `8,615 B -> 8,249 B`).
- **Rust helper cleanup & docs (`src/guard/ledger.rs`, `Cargo.toml`, `Cargo.lock`, `docs/roadmap.md`):**
  - Extracted `resolve_bugbot_coord_base_dir` in `src/guard/ledger.rs` to remove duplicated ancestor-walk logic between `find_bugbot_coord_dir_readonly` and `resolve_bugbot_coord_dir`.

## [2.4.5] — Review Intelligence & Convergence (`#91`, 2026-12-17)

Improves review coverage, analytical finding lineage, root-cause expansion, convergence control, and optional native Bugbot integration without increasing always-on context (`13,779 B`, `0` warnings) or adding commands, agents, Cargo dependencies, or Git hooks. Live Cursor Bugbot execution and cross-host runtime telemetry remain `NOT_VERIFIED` / `UNKNOWN`.

- **Fail-closed optional `[review] bugbot` config, pre-dispatch identity & readiness gates (`src/config.rs`, `src/cli.rs`, `src/lib.rs`, `src/guard/{ledger,runs,paths,merge_policy}.rs`, `config/config.example.toml`, `docs/configuration.md`):**
  - Supports `"off"` (default, zero Bugbot dispatch/probing/ledger keys/budget impact), `"auto"` (native Bugbot with graceful B3 fallback and honest status/stale/partial reporting), and `"required"` (enforces pre-dispatch `bugbot_dispatch_id`, `--bugbot-scope` fidelity, single full-PR dispatch reuse, authoritative `review-loop/active-ledger` + `<slug>/ledger.md` discovery in `run-check`, and readiness blocking in `merge-policy-check` even with `auto_merge=disabled` or `--review-status PASS`).
  - Unknown `review.bugbot` values and malformed/symlinked/tracked `config.toml` layers fail closed without silent fallback (`CONFIG_INVALID`/`CONFIG_FAIL` exit `1` in `config get`/`set`/`validate`; `LEDGER_FAIL`/`LEDGER_BLOCKED` exit `2` in `review-ledger`; `MERGE_BLOCKED` exit `1` in `merge-policy-check`).
  - Tracks unresolved findings separately for each ledger sharing a snapshot. Reusing a result preserves other ledgers’ blockers, and changing snapshots within the same review cannot reset the Bugbot budget.
- **Review intelligence & convergence contracts (`review-loop/convergence.md`, `review-loop/{spec,strategy,hierarchical}.md`, `workflows/{ship,research-ship}.md`, `workflows/references/dispatch-naming.md`, `skills/engineering/code-review/SKILL.md`, `skills/engineering/pr-feedback/references/thread-lifecycle.md`, `agents/{b3-reviewer,b3-fixer}.md`):**
  - Establishes immutable `S0` snapshots, explicit scope accounting (distinguishing reviewed vs justified skip vs truncated/incomplete), 4-axis analytical finding distinction (`Origin`, `Discovery`, `Relationship`, `Evidence`) without inferencing origin from discovery order, invariant-first root-cause expansion + batch fixing, non-linear trajectory breakers, and cross-stage review reuse without `HEAD`-only staleness bugs.
- **Cross-host & Cursor migration guidance (`adapters/cursor/README.md`, `adapters/README.md`):**
  - Documents personal Cursor Bugbot rule migration to prevent double dispatch without mutating user-owned config, plus a minimal live Cursor acceptance procedure.
- **Acceptance & regression suite (`tests/review_convergence_acceptance.rs`, `tests/config_and_routing.rs`, `tests/eval_contracts.rs`, `.github/workflows/ci.yml`):**
  - Combines real `b3` CLI integration checks (`A01`–`A08`, `B03`–`B06`/`B08`, `F01`–`F08`, `H01`–`H08` CLI/contract gates), `off`/`auto`/`required` config & ledger enforcement, offline replay (`C`/`D`/`E`/`G`/`I` including the mandatory 15-bug / 13-round replay + 6 control variants), and v2.4.5 budget/hygiene contracts.

## [2.4.1] — Full-System Stabilization & Regression Audit (`#87`, `99d52f1`)

Stabilization, security hardening, and simplification release across the entire B3 Harness repository (zero new features, commands, skills, or Cargo dependencies; `always_on_total` unchanged at `13,779 B`, `0` warnings).

### Security & Guard Hardening
- **Review ledger & merge policy (`src/guard/{ledger,merge_policy,scope,mechanical,symbol,inventory}.rs`):**
  - Case-insensitive unresolved finding tag detection in `review-ledger` (`A1`).
  - Block 0-unit `LEDGER_GATE_PASS` on `HIGH`/`CRITICAL` diffs and enforce non-CRITICAL noise-contributed specialists (`A2`).
  - Prevent `merge-policy-check` from swallowing ledger errors or bypassing `require_review` (`A3`).
  - Enforce `git write-tree == git merge-tree --write-tree` in `pre-merge-commit` hook to block evil merges (`A4`).
  - Fail closed on untracked/tracked binary executable code (`auth_security`), handle non-UTF-8 untracked files losslessly, unify Git C-quoted diff header unescaping (`parse_git_diff_header_path`, stripping trailing `\t` delimiters before unquoting across `scope`, `mechanical`, `symbol`, and `hook/event`), and preserve lockfile delta visibility in `diff-scope --prev-sha` (`A5`–`A7`, `F07`).
  - Refresh `head_sha` and scope hashes on cross-unit `REVIEWED` updates, forbid `EXHAUSTED -> OK` budget reset, reject duplicate `unit_id` / non-positive `delta` / non-monotonic `seq`, and include staged deletions in `mass_delete` (`A8`–`A9`).
- **Run ownership, worktrees & packets (`src/guard/{runs,paths,packets,freshness,cache}.rs`):**
  - Case-fold `run_id` comparisons on Windows/macOS across pointer scanning, adoption, pruning, and write-target checks (`B1`).
  - Harden `run-check` attention & `CANDIDATE_READY` gating for unhealthy reservations, unproven non-claim evidence, and `PASS` runs with open findings or unexpected dirty paths (`B2`).
  - Tighten `extract_consumed_output_fs_path` to block NTFS ADS colon spoofing (`README:ads`) while preserving task-prefixed outputs (`B3`).
  - Enforce freshness on `isolated_unintegrated` tasks and verify integrated commit ancestry + post-commit scope stability (`B4`).
  - Use repo case-sensitivity in packet/freshness/cache path matching, tolerate lockless `NotFound` races in pointer scans, reject primary `wt_root` in `ISOLATED_WRITES` dispatch, and guard non-monotonic packet trimming (`B5`–`B10`).
- **Context resolution & measurement (`src/context.rs`):**
  - Enforce exact target case in thin `CLAUDE.md` bridge deduplication so `@agents.md` never deduplicates `AGENTS.md` (`D1`).
  - Normalize Windows 8.3 short paths and macOS `/private/{tmp,var}` prefixes in `strip_dir_prefix`, preserve repo-root-relative new/deleted paths from nested subdirs, and warn on symlinked/unreadable `rules/` or `agents/` files in `b3 context measure` (`D2`–`D5`).
- **Hooks & Git tripwires (`src/hook/{dispatch,event,install,mod}.rs`):**
  - Restrict linked-worktree write redirection strictly to unconstrained primary worktrees (`D6`).
  - Prevent Codex `apply_patch` hunk lines (e.g., SQL comments `--- ...`) from being misparsed as unified-diff paths (`D7`).
  - Harden `BeforeCommand` Git tripwires for unquoted Windows paths, short-option value clusters (`-m"init" --no-verify`), and `git push`/`git merge --no-verify` (`D8`).
  - Preserve co-located non-B3 user hooks during `Grouped` hook installation/upgrades and validate symlink ancestors in `resolve_project_root_dir` (`D9`–`D12`).
- **Core verification, FS/Git, process, config & TOML (`src/guard/verify.rs`, `src/{fs,git,process,config,cli,lib,toml_lite}.rs`):**
  - Wrap Windows `verify-run` commands in `try { ... } finally { ... }` (preventing early-`return` masking without breaking native stderr) and require a verified `pipefail`-capable POSIX shell (`-e -o pipefail -c`) on Unix, failing closed with `VERIFY_INFRA_FAIL` when unavailable (`C1`, `F02`).
  - Fail closed on reparse ancestors in `ensure_worktree_path_untracked`, expand Windows 8.3 aliases in `test_contained_repo_path` and `test_wave_path_contained`, and harden pure-FS Git dir verification against custom `core.worktree` while supporting verified submodules (`C2`–`C4`).
  - Auto-discover enclosing Git root from subdirs and fail closed on `--run-id`/`--namespace` outside a repo, fix Unix `HOME` > `USERPROFILE` precedence, reject drive-relative paths, prefer `git.exe` over `.cmd`/`.bat` shims, guard post-reap Unix `kill(-pid, 9)`, boundedly drain reader/writer threads across all error-return branches in `run_command_timed_with`, validate `--confirmed-model` control chars, fix `CAPABILITY_WARNING:` prefix & `--scope personal|project` help text, and reject bare `\r` in TOML (`C5`–`C10`, `F05`).
- **PR lifecycle, host adapters & bootstrap (`src/pr/{github,verify}.rs`, `src/adapters/{antigravity,product,sync,common}.rs`, `scripts/bootstrap-b3.sh`):**
  - Unblock `PR_POST_WRITE_UNVERIFIED` reconcile deadlock when `created_id` is null (`E1`).
  - Fail closed on GitHub's 3,000-file PR truncation limit, paginate >300-file commit lookups, share structured HTTP 404 detection, bind `issue_url` to exact `owner/repo` + PR number, validate `created_id` format, and verify inline comments using collision-free `(path, line, side, body)` tuple multisets (`E2`–`E5`, `E9`, `F04`).
  - Detect legacy `b3-ai-engineering` Antigravity plugin coexistence, enforce B3 link ownership on `install product --force` and `sync --force`, prune stale B3-owned product skill links, read `product_root/.b3/home`, and surface actionable stale-lock guidance in `bootstrap-b3.sh` (`E6`–`E9`).
- **CI & Docs:** Added Windows CI shard completeness contract test (`tests/eval_contracts.rs`) and reconciled CLI/doc references.

## [2.4.0] — Adaptive Execution & Context Intelligence (`#86`, `854036b`)

- Pure-FS 0-Git hierarchical directory-local instruction discovery & advisory path-derived skill hints (`b3 context resolve` + `run-check --packet`/`--resume-packet` integration).
- Adaptive verification scope recommendation (`diff-scope` `recommended_verify_scope` + `verify-run --reuse-from auto`) and lockfile/manifest delta integrity (`F01`–`F13`).
- 5-tier live-first code navigation, unified discovery-noise separation, and 8-scenario v2.4 evaluation corpus (`evals/workflows/context-intelligence/`).

## [2.3.2] — Invocation Model Inheritance & Context Hygiene (`#85`)

- Session-isolated `--inherit` model routing (`b3 config get --route ... --inherit` and `--run-id`/`--namespace` run context) with fail-closed static-pin conflict checks.
- Reconciled always-on static context baseline (`13,779 B`, `0` warnings).
