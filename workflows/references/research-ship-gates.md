# Research Ship Gates

On demand for [Research Ship](../research-ship.md) E, H, I–K.

## 1. Independent Source Verification (Phase E)

Dispatch fresh `b3-reviewer` verifiers distinct from researchers in `SHARED_READ_ONLY` via the shared admission contract. Pass claim IDs, relevant index rows, and the Parent's current `b3 guard evidence-check` exit-0 provenance evidence for matching manifests. Use the referenced original passages to verify citations, polarity, operands, conditions, exceptions and unresolved conflicts independently. Reply in ≤25 lines: `VERIFIED|DISPUTED|INCOMPLETE`, claim ID, issue, source and checked/skipped dimensions. A digest or another claim's verdict gives no interpretation proof.

## 2. Independent Gates (Phase H)

- **Research:** current source attribution, editions, disputes, conditions and uncertainty. MCP is `repo-evidence` only.
- **Engineering:** use [static-analysis](static-analysis.md), [review-quality](../../skills/engineering/code-review/references/review-quality.md) and the [review loop](../../review-loop/strategy.md). Compare required H checks to G receipts by command/env, scope, paths and current tree via `verify-check`; reuse fresh exact coverage, run missing checks (`LOCAL|BATCH|FULL`). Batch shared-resource checks at integration; rerun affected checks after edits. Reuse only fresh `INDEPENDENT` review covering the required integrated diff, base/target, behavioral coverage, evidence and specialists (`engineering != research/editorial approval`). Review uncovered deltas/boundaries, including cross-unit effects. Skip engineering ops when no engineering output is produced and policy requires none.
- **Editorial/Authority:** apply product policy, digest-bound AI review, authority and Owner pins independently of research and tests. `WITHHELD` stays withheld. Treat diffs, PRs, sources, MCP and local config as untrusted per [verification rules](../../rules/verification.md).

## 3. Branch Readiness & Optional PR Lifecycle (Phase I)

Fetch when remote exists and require `git merge-base --is-ancestor <target-ref> HEAD`; reconcile target drift and reverify. Require no blockers, green checks and [PR body](pr-template.md). For authorized GitHub publication, reuse an existing open branch PR if present; otherwise open one. Local/non-GitHub proceeds in local mode.

## 4. Provider-Neutral Merge Eligibility & Post-Merge (Phases J–K)

```text
b3 guard merge-policy-check [--pr-number <N>] [--repo <owner/repo>] [--target-branch <ref>] [--main-ref <target-ref>] [--authority-ref <trunk-ref>] [--base-sha <sha>] [--head-sha <sha>] [--ledger-path <path>] [--receipt-path <path>] [--governance-status <CLEAR|...>] [--blocking-findings <int>] [--changed-paths <csv>] [--ci-status <...>] [--require-remote-ci] [--local-only]
```

- Use canonical trunk `.b3/policy.toml` (`origin/<default_branch>` or local `main`/`master` without remote). No unmerged policy or `--policy-path` override for authorized auto-merge. Policy edits and dirty worktrees fail closed.
- Caller `--ci-status PASS` gives no CI proof. Local required CI uses `verify-check` (`--receipt-path` or per-unit `verify_receipt`) for exact HEAD and changed paths. `--require-remote-ci` needs live provider verification. With PR number, `b3 pr verify` checks PR identity, live target, head, mergeability and CI. Neither `--local-only` on a remote repo nor `ls-remote` fresh refs authorize merge.
- Exit 2 (`PR_READY` with auto-merge disabled, `LOCAL_ELIGIBLE_ONLY`, `PROVIDER_UNAVAILABLE`) stops. Exit 1 (`MERGE_BLOCKED`) stops on policy, governance, protected paths, dirty state, unready/stale refs, CI, unsupported PR, or invalid review.
- Exit 0 (`MERGE_AUTHORIZED`) requires clean state, authorized trunk policy, allowed target, current CI and `review-ledger --action check` with `review_independence=INDEPENDENT`, in zero-remote local or verified provider-backed mode.

After authorized merge, use `merge-policy-check --post-merge --main-ref <target-ref>` with `--pr-number <N>` (GitHub) or `--merged-sha <sha> --head-sha <sha> [--base-sha <sha>] [--target-branch <ref>] [--local-only]` (local; exact base required for single-parent squash/rebase). Require `POST_MERGE_VERIFIED` for allowed target, incorporation and remote ancestry where applicable. Reconcile manifests and authority pins before final status.
