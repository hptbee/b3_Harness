# Pull Request Communication Contract (On-Demand)

Canonical provider-neutral contract for PR communication across all delivery and feedback workflows. Load **only** when creating, updating, or reviewing a PR; never load into always-on sessions.

A PR is a long-lived delivery unit spanning multiple commands, commits, fixes, refactors, review rounds, and contributors (human or agent). Never assume one PR equals one command, run, or commit.

## 1. Four Responsibilities (Strict Separation)

| Surface | Responsibility | Canonical Owner / Transport |
| --- | --- | --- |
| **1. PR Description** | Cumulative current state of the entire `base..head` diff | **This document** → `{RUN_DIR}/pr-body.md`, published via `b3 pr describe` (`gh pr create` for initial open) |
| **2. PR Update Comment** | Incremental meaningful changes since prior PR communication | **This document** → `{RUN_DIR}/pr-update.md`, published via `b3 pr comment --mode summary --event COMMENT` |
| **3. PR Review Comment** | Actionable `CONFIRMED` findings (inline preferred; summary fallback) | [`review-template.md`](../../skills/engineering/code-review/references/review-template.md) → `b3 pr comment --mode both\|inline\|summary` |
| **4. PR Thread Reply** | Direct evidence-based response to an existing finding | [`reply-template.md`](../../skills/engineering/pr-feedback/references/reply-template.md) → `b3 pr reply` + `b3 pr resolve` |

Keep all published PR text tool-neutral: never emit internal command history, orchestration logs, agent roles, or token telemetry in external PR prose. Never claim verification without executed evidence.

## 2. PR Description (Cumulative Living State)

Render to `{RUN_DIR}/pr-body.md` (or external temp file cleaned immediately if no run dir exists; never dirty the working tree).

### Default Structure (Omit Empty or Irrelevant Sections)

````markdown
## Summary
<!-- 1–3 concise sentences describing what the complete PR achieves and why. -->

## Changes
<!-- Functional areas of the cumulative base..head diff; adapt by change type below. -->

## Verification
<!-- Executed checks, exact scope (PR-wide vs targeted), counts/results, and honest limitations/stale notes. -->

## Risks & Limitations
<!-- Breaking changes, migrations, rollout/rollback constraints, unverified platforms or hosts. -->

## Related Issues
<!-- Closing/referencing issue links (omit if none). -->
````

### Dynamic Adaptation Rules
- **Bug fixes:** State user/system impact, confirmed root cause, concrete resolution, and regression test coverage.
- **Features:** Describe observable behavior, contracts/APIs, and backward compatibility.
- **Refactors:** State preserved external behavior and affected internal boundaries.
- **Mixed PRs:** Group cumulative changes by functional area rather than chronological commits or B3 commands.
- **Repository templates:** If the repo defines `.github/pull_request_template.md`, `.github/PULL_REQUEST_TEMPLATE.md`, `docs/pull_request_template.md`, or `.github/PULL_REQUEST_TEMPLATE/*.md`, map content into its required structure without leaving unfilled placeholder boilerplate.
- **Preservation & pruning:** Retain valid ongoing changes and all human-authored prose/custom sections (`--preserve-human-sections`); remove reverted, superseded, or obsolete claims. Distinguish PR-wide full verification from targeted/partial runs, and clearly mark or refresh stale verification whenever `HEAD` moves after checks ran.

## 3. PR Update Comments (Incremental Progress)

Publish a top-level PR conversation comment **only** when meaningful progress warrants notifying reviewers (e.g., review fixes pushed, follow-up bug fix landed, verification refreshed). Coalesce multiple commits and multiple commands into one concise update.

````markdown
### Update — <Concise milestone or fix scope>

- <Concrete change or resolved finding summary.>
- <Preserved behavior or contract note.>

**Verification**
- <Executed check scope & observed counts, e.g. `24 targeted tests passed; full suite pending.`>

**Commits** `<short_sha1>`, `<short_sha2>`
````

**Avoid:** posting one comment per commit or command, repeating the full PR description, emitting duplicate comments on retries (idempotent key/op hash required), exposing internal orchestration details, or posting empty announcements when no code/verification state changed.

## 4. Lifecycle & Reconciliation Procedure

Before creating or updating a PR description or update comment:
1. **Read remote state:** Inspect existing PR body, base/head SHAs, and comments (`b3 pr fetch --include-bodies`, capturing `head_sha`, `base_sha`, and `body_sha256`).
2. **Inspect cumulative & incremental diffs:** Diff `merge-base(base, head)..head` cleanly (handling rebases, squashes, amends, and reverted commits) and identify meaningful changes since the last published update comment or description SHA.
3. **Reconcile claims & verification freshness:** Drop claims reverted in current `base..head`; distinguish full PR-wide verification matching `head_sha` from earlier targeted runs (`--verified-head <head_sha>` fails closed on drift).
4. **Preserve human work & guard concurrency:** Publish updated descriptions via `b3 pr describe --expected-head <head> --expected-body-sha256 <sha> --verified-head <verified_sha> --preserve-human-sections --body-file {RUN_DIR}/pr-body.md --authorize-write` (after `--draft`), which fails closed (`PR_CONCURRENT_BODY_MODIFIED`) if concurrent human/agent edits modified the remote body and skips idempotently on retries.
5. **Publish coalesced updates:** Post incremental updates via `b3 pr comment --mode summary --event COMMENT --expected-head <head> --summary-file {RUN_DIR}/pr-update.md --authorize-write`.
