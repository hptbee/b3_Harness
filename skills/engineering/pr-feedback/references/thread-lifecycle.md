# PR Thread Lifecycle, Freshness & Idempotency

SCM-neutral rules governing classification, canonical verification-bound thread resolution, freshness/race handling, idempotency, and Research Ship governance.

## 1. Review Threads vs. General PR Comments

| Target kind | Reply behavior | Thread resolution |
| --- | --- | --- |
| `review_thread` | Direct inline thread reply; on an already-resolved thread, reply inline (or cite permalink) only when authorized without unexpectedly altering resolved state | Eligible only when all §3 gates pass |
| `general_comment` | PR conversation reply including a reliable reference or permalink to the original comment | **Never** — general comments are not resolvable review threads |

## 2. Classification -> Allowed Actions Matrix

Validate every item technically against current PR `HEAD`, requirements, YAGNI caller grep, and tests before accepting reviewer suggestions; when coupled items share an unclear ask, request clarification (`NEEDS_CLARIFICATION`) before applying partial edits.

| Classification | Code change | Reply status | Eligible to resolve (`review_thread` only) |
| --- | --- | --- | --- |
| `CONFIRMED` | Fix root cause (`problem-solving` + `verification` + `b3-reviewer`) | Fixed (`--status fixed`) | **Yes**, only after fix is pushed to remote PR `HEAD`, validated in code/tests, and §3 gates pass |
| `PARTIALLY_FIXED` | Partial fix landed; remainder open or unverified | Partially fixed (`--status partially-fixed`) | **No** — always leave open until full root cause passes §3 gates |
| `ALREADY_FIXED` | None | Already addressed (`--status already-addressed`) | **Yes**, only with §3 bound canonical verification proving the fix on remote PR `HEAD` |
| `DUPLICATE` | Consolidated with primary root cause | Fixed / Already addressed (citing primary thread) | **Yes**, only after primary root-cause fix passes §3 gates (`primary_thread_id` remotely resolved) |
| `OUTDATED` | None | Already addressed or Needs clarification | **No** directly — reclassify to `ALREADY_FIXED` with bound verification first, else leave open |
| `DISAGREED` | None | Disagreed (`--status disagreed`) | **No** — always leave open |
| `DEFERRED` | None | Deferred (`--status deferred`) | **No** — always leave open |
| `NEEDS_CLARIFICATION` | None | Needs clarification (`--status needs-clarification`) | **No** — always leave open |
| `BLOCKED` | None | Deferred / Needs clarification (explicit blocker) | **No** — always leave open |

## 3. Resolution Verification & Gates (All Mandatory)

Caller-supplied `PASS` flags, commit ancestry, and touching the same file are **not** semantic proof of resolution. A `review_thread` may be resolved only when **all** hold:
1. Separate explicit resolve authorization is granted.
2. Bound verification evidence (`schema=b3-pr-verify-evidence-v1`) matches exact repository, PR, current `HEAD` SHA, `thread_id`, `fix_commit`, remote `thread.path`, `resolution_basis`, `checked_command`, and substantive summary.
3. Canonical B3 verification (`b3 guard verify-check` against exact remote PR `HEAD`, expected command, required target/fix paths — rejecting duplicate/malformed receipt fields, stale fingerprints, and ancestor-only HEADs) returns `VERIFY_VALID`, **plus** clean non-ignored index and working tree (ignoring legacy `.b3/{ship,research-ship}/` checkpoints; canonical state lives under `~/.b3/state/<repo-key>/`) and exact committed-tree fingerprint match against `expected_head` (`ls-tree` + `hash-object`).
4. Remote PR is `OPEN`, remote `HEAD == expected_head`, `fix_commit` is a remote ancestor of `HEAD` (`identical|ahead`, `behind_by == 0`), **and** remote `fix_commit` modifies all verified paths.
5. Immediate pre-write remote freshness **and** local exact-commit verification rechecks pass before mutation; post-write remote verification confirms `isResolved == true`, target ownership, and unchanged `OPEN` + `HEAD`. If trustworthy exact-commit verification cannot be established, leave the thread open.

## 4. Mutation Freshness, Race Windows & Explicit Reconciliation

- **Pre-write recheck:** Recheck remote PR `state == OPEN` and `headRefOid == expected_head` immediately before every mutation (after all reads).
- **Explicit outcomes:**
  - `blocked_before_write` (`mutated: false`): PR closed, stale HEAD, auth/verification failure, key collision, remote mismatch, or active lock.
  - `mutated_but_stale` (`mutated: true`, `PR_POST_WRITE_HEAD_MOVED`): mutation landed remotely, but PR state/HEAD changed concurrently.
  - `mutated_unverified` (`mutated: true`, `PR_POST_WRITE_UNVERIFIED`): post-write verification could not confirm remote object/state/content.
- **No false clear on `fetch`:** Read-only retrieval NEVER clears pending mutation state. Dependent writes stay blocked until `reconcile` checks each pending operation against live remote objects and classifies `CONFIRMED_SUCCESS`, `CONFIRMED_ABSENCE`, `STALE_MUTATION`, or `UNCERTAIN` (keeping writes blocked while `UNCERTAIN`).
- **Provider limits:** GitHub APIs do not provide server-side atomic check-HEAD-and-mutate transactions; pre/post checks shrink the race window and detect races without claiming server-side atomicity.

## 5. Stale Review Handling & Inline Diff Validation

- **Reuse vs delta:** Reuse an existing B3 review only when `reviewed_sha == remote_head`, scope, and evidence remain valid. If `HEAD` moved, inspect `git diff <reviewed_sha>..<current_head>`. Revalidate findings whose anchors, dependencies, or verification changed. Retain unaffected evidence with its original provenance and confirm that it still covers the new HEAD.
- **Strict diff hunk validation:** Parse and verify unified diff hunk line counts and completeness (preserving additions, deletions, context lines, and `LEFT`/`RIGHT` anchors). Reject malformed, truncated, or missing patches (`PR_DIFF_UNAVAILABLE`); never guess anchors.
- **Review Loop:** Publish only the final verified outcome when authorized — never intermediate iteration spam.

## 6. Single-Writer Ownership, Canonical State, Locking & Revalidated Idempotency

- **Canonical state identity:** Every external mutation automatically uses one repository-and-PR state file under `<git-common-dir>/b3/pr-feedback/` shared across the primary checkout and all local worktrees (`--state-file` overrides rejected; non-git directories fail `PR_FILE_GUARD`). Read-only `fetch` and `--draft` remain lightweight without creating state or lock files.
- **Single-writer parent ownership:** Parallel workers may investigate, edit/test their own assigned files, and run read-only `fetch` or `--draft`, returning proposed replies/evidence to the parent orchestrator. External mutations (`comment`, `reply`, `resolve`, `reconcile`) fail closed (`PR_MUTATION_OWNER_REQUIRED`) when invoked from linked Git worktrees (`git-dir != git-common-dir`, including `--repo-root` bypasses) or worker contexts (`B3_PR_MUTATION_ROLE=worker` / `B3_SUBAGENT=1`). Honest scope limit: separate full clones or unflagged processes running directly inside the primary checkout are serialized by the local lockfile rather than distinguished as workers.
- **PID + host liveness lock:** Never reclaim locks based solely on wall-clock age. Reclaim a same-host lock only when its recorded PID is confirmed dead (`ESRCH`), serialized via an atomic `.reclaim` mutex + re-check; fail closed on active, cross-host, or unverifiable locks.
- **Revalidated idempotency & in-place bot updates:** Every external reply/comment carries an actor-scoped `<!-- pr-key:<key>;op=<16hex> -->` identity (auto-derived if omitted). Before returning `PR_IDEMPOTENT_SKIP`, revalidate the actual remote object's content, target, actor, event/state (rejecting dismissed reviews or edited comments as `PR_REMOTE_STATE_MISMATCH`), and commit SHA. For bot comments edited in place (`updated_at` advances while comment ID/created timestamp stay fixed), key re-triage on `(comment_id, updated_at, body_sha256)` so updated bot findings are not skipped. Best-effort client deduplication only — not server-enforced exactly-once delivery.

## 7. Research Ship Governance

Under `/b3-research-ship`:
1. Reviewer feedback on code/formatting/tests may be handled normally with full canonical verification.
2. Never apply edits weakening research provenance, contradicting verified primary sources, or altering editorial/release claims without re-verification (`DISAGREED` / `BLOCKED`).
3. Thread resolution or `APPROVE` comments never satisfies editorial approval, product-authority sign-off, or release authorization.

## 8. Cumulative PR Descriptions & Update Comments

- Reconcile the living PR description (`workflows/references/pr-template.md`, `b3 pr describe --preserve-human-sections`) whenever changes materially alter PR scope, behavior, risks, or PR-wide verification — checking `body_sha256` CAS (`PR_CONCURRENT_BODY_MODIFIED`), `--verified-head` (`PR_STALE_VERIFICATION`), repository PR templates, and human custom sections.
- Coalesce meaningful follow-up progress (multiple commits/commands) into a concise incremental **PR Update Comment** (`b3 pr comment --mode summary --event COMMENT`) rather than repeating the PR description or posting once per commit.
