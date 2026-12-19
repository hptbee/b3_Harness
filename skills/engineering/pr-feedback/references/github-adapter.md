# GitHub SCM Adapter (`b3 pr`)

Native GitHub provider CLI for `skills/engineering/pr-feedback/SKILL.md`. Read-only PR inspection guidelines remain in [`github-pr-review.md`](../../code-review/references/github-pr-review.md); all PR feedback reads and authorized writes route directly through `b3 pr <fetch|reconcile|reply|resolve|comment>`.

## Prerequisites, Transport, State & Limitations

- Requires authenticated `gh` CLI (all PR feedback & verification commands execute in native `b3` with zero Node.js or runtime dependencies, zero npm packages, and zero new MCP servers).
- **Safe transport & stdout:** All GraphQL queries/mutations and REST POSTs pass structured JSON via `gh api ... --input -` (`stdin`).
- **Unified file & path guards:** Rejects symlinks/reparse points on leaf and ancestor directories, `..` traversal, UNC/mixed-slash `^[\\/]{2}`, drive-relative paths, ADS `:`, Windows reserved device names (`CON`, `NUL .`, `CON .txt`), oversized inputs (`>256 KiB` / `>65536` chars), and corrupt state JSON; strips UTF-8 BOM.
- **State, single writer & provider limits:** Enforces `thread-lifecycle.md` §4 & §6 via `<git-common-dir>/b3/pr-feedback/<owner>__<repo>__pr-<pr>.state.json` (`--state-file` rejected, `PR_FILE_GUARD` outside git), `PR_MUTATION_OWNER_REQUIRED`, PID lock/reclaim, pre/post `OPEN`+`HEAD` checks, `<!-- pr-key:<key>;op=<16hex> -->`, and explicit `reconcile`.

## Subcommands & Flags (`b3 pr <cmd> ...`)

### 1. `fetch` (read-only; share across parallel analyzers; never clears pending state)
```text
b3 pr fetch --repo <owner/repo> --pr <N> [--include-resolved] [--include-bodies] [--thread-id <ids> | --comment-id <ids>] [--max-pages <M>]
```
- Metadata-first returns inline IDs and `updated_at` without bodies. `nested_comments_omitted` marks partial thread metadata. Use comma-separated `--comment-id` for changed or unproven inline versions and `--thread-id` when full thread coverage is needed. Both deduplicate in first-seen order and batch requests. Full fetches skip nested pages for hidden resolved threads.
- GraphQL feedback reads check HEAD and state. One final header recheck also covers discovery through the REST comments read. Discard `PR_STALE_HEAD` or `PR_STALE_STATE` results. Comment edits can occur at the same HEAD. Treat missing versions as unproven and use the targeted response's `updated_at` and raw `body_sha256` for fetched evidence.
- Sanitizes all PR text (control/bidi/tag chars, delimiter breakout) inside `BEGIN_UNTRUSTED_PR_DATA` / `END_UNTRUSTED_PR_DATA`.

### 2. `reconcile` (pending-operation recovery; single-writer parent)
```text
b3 pr reconcile --repo <owner/repo> --pr <N> [--repo-root <dir>] [--max-pages <M>]
```
- Acquires the canonical PR lock and verifies every `PENDING` / `reconciliation_required` record against live remote objects (`verify_remote_object`), classifying `CONFIRMED_SUCCESS`, `CONFIRMED_ABSENCE`, `STALE_MUTATION`, or `UNCERTAIN`.
- Clears pending blocks only on `CONFIRMED_*` / `STALE_MUTATION`; exits `2` (`PR_RECONCILIATION_UNCERTAIN`) and keeps writes blocked when uncertain.

### 3. `reply` (single-writer parent when `--authorize-write`; workers may run `--draft`)
```text
b3 pr reply --repo <owner/repo> --pr <N> [--repo-root <dir>] --expected-head <sha> \
  --target-kind review_thread|general_comment --target-id <id> \
  --body-file <path> [--idempotency-key <key>] \
  [--authorize-write] [--draft] [--max-pages <M>]
```
- Targeted `node(id)` (`review_thread`) or `GET issues/comments/<id>` (`general_comment`, prepending `> Replying to [comment #<id>](<html_url>)`).
- Enforces `thread-lifecycle.md` §4 & §6 (`PR_KEY_COLLISION`, `PR_REMOTE_STATE_MISMATCH`, pre/post `OPEN` + `HEAD` checks, posts without resolving, and verifies the created remote object).

### 4. `resolve` (single-writer parent when `--authorize-resolve`; workers may run `--draft`)
```text
b3 pr resolve --repo <owner/repo> --pr <N> [--repo-root <dir>] --expected-head <sha> \
  --thread-id <id> --fix-commit <sha> --evidence-file <path> \
  [--authorize-resolve] [--draft] [--max-pages <M>]
```
- Enforces `thread-lifecycle.md` §3 against GitHub APIs: `b3 guard verify-check` against remote PR `HEAD` + `COMMIT_TREE` (`ls-tree` manifest hash against `expected_head`), `thread.path == evidence.target_path`, `DUPLICATE_FIXED` `primary_thread_id` (and `fix_commit` touching `thread.path`), remote `compare` ancestry (`identical|ahead`, `behind_by == 0`), `GET commits/<fix_commit>` modifying verified paths, and `resolveReviewThread` post-write confirmation (`isResolved == true`, ownership, `OPEN`, `HEAD`).

### 5. `comment` (single-writer parent when `--authorize-write`; workers may run `--draft`)
```text
b3 pr comment --repo <owner/repo> --pr <N> [--repo-root <dir>] --expected-head <sha> \
  [--mode both|summary|inline] [--event COMMENT|APPROVE|REQUEST_CHANGES] \
  [--summary-file <path>] [--inline-json <path>] [--idempotency-key <key>] \
  [--authorize-write] [--authorize-review-event APPROVE|REQUEST_CHANGES] \
  [--draft] [--max-pages <M>]
```
- Defaults to `--mode both` and `--event COMMENT`; `--draft` is orthogonal to mode. Validates `--inline-json` (`CONFIRMED`, `CRITICAL|HIGH|MEDIUM|LOW`, positive line, `RIGHT|LEFT`) against live `pulls/<pr>/files` per `thread-lifecycle.md` §5 and rejects verbatim duplication of full inline bodies in `--summary-file`.
- `--mode both` requires `--inline-json` (pass a JSON file containing `[]` for intentional summary-only); omitted `--inline-json` is rejected (`PR_INVALID_ARGS`). In `both`, every verified current-diff anchored finding is posted inline, unanchorable confirmed findings are appended to the summary with explicit reasons (never inventing anchors), and `[]` publishes a summary-only review (`effective_mode: "summary"`). In `inline`, unanchorable findings fail closed without changing mode. Inline publication failures never silently downgrade to summary-only.
- `--draft` runs locally without live diff anchor validation and marks its output provisional (`provisional: true`, `anchors_validated: false`, `effective_mode_provisional`, and `unanchorable_findings: null` when inline findings are present). Result JSON exposes `requested_mode`, `effective_mode`, `eligible_findings`, `posted_inline_count`, `unanchorable_findings`, and `failures` alongside existing fields, and enforces `thread-lifecycle.md` §4 & §6 (`PR_IDEMPOTENT_SKIP` revalidation, pre/post `OPEN` + `HEAD` checks, and post-write verification).

## Exit Codes

- `0`: `PR_FETCH_OK`, `PR_RECONCILE_OK`, `PR_DRAFT_OK`, `PR_REPLY_OK`, `PR_RESOLVE_OK`, `PR_COMMENT_OK`, `PR_IDEMPOTENT_SKIP`, `PR_ALREADY_RESOLVED`.
- `1`: `PR_INVALID_ARGS`, `PR_TARGET_MISMATCH`, `PR_NOT_RESOLVABLE`, `PR_INVALID_ANCHOR`, `PR_FILE_GUARD`, `PR_POST_WRITE_UNVERIFIED`, `PR_STALE_STATE`, `PR_PAGINATION_TRUNCATED`, `PR_API_ERROR`.
- `2`: `PR_AUTH_REQUIRED`, `PR_EVENT_UNAUTHORIZED`, `PR_MUTATION_OWNER_REQUIRED`, `PR_NOT_OPEN`, `PR_STALE_HEAD`, `PR_VERIFY_REQUIRED`, `PR_FIX_NOT_REMOTE`, `PR_DIFF_UNAVAILABLE`, `PR_KEY_COLLISION`, `PR_REMOTE_STATE_MISMATCH`, `PR_CONCURRENT_LOCK`, `PR_RECONCILIATION_REQUIRED`, `PR_RECONCILIATION_UNCERTAIN`, `PR_PAGINATION_INCOMPLETE`, `PR_POST_WRITE_HEAD_MOVED`.
