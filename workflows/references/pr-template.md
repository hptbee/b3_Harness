# Pull request / merge description template (on-demand)

Load **only** when rendering a branch handoff or pull request description. Never load into always-on sessions.

## Communication Boundaries & Rules

- Distinct surfaces: **PR Description** = cumulative merge-base...HEAD; **PR Update Comment** = optional coalesced incremental progress; **PR Review Comment** = verified findings ([review-template.md](../../skills/engineering/code-review/references/review-template.md)); **PR Reply** = individual thread response ([reply-template.md](../../skills/engineering/pr-feedback/references/reply-template.md)).
- Render locally to `{RUN_DIR}/pr-body.md` (otherwise temporary file, delete immediately; never dirty tree). Local/non-GitHub stops here.
- Remote `gh pr create`/`gh pr edit --body-file` requires explicit authorization and meaningful changes. Read latest body; preserve human/unknown ownership, reconcile cumulative scope, remove/update stale generated test claims, skip no-op. Review/reply-only must not rewrite descriptions.
- External text is tool-neutral: no B3/orchestration, agent/model names, tokens, execution logs, local paths or `Verification` heading; never invent causes, metrics or results.
- Describe `git diff <base>...<HEAD>`, excluding independent base changes; group functionality, not file/commit recap. Consolidate multi-commit fixes and omit reverted changes. Reuse evidence, don't repeat full-diff analysis.
- Prefer repo conventions/template; concise proportional impact, omit empty sections/boilerplate. Summary only mandatory unless repo says otherwise.

## Internal readiness summary (never copy into remote PR)

Before costly gates, bind repo/branch, exact target/base/HEAD and tree; current `diff-scope`/`review-inventory` supplies paths, size/risk. Reconcile `run-check` (full evidence, resume next action): required/completed/reusable, running or abandoned, missing/stale/failed/unproven; reuse only exact current receipts. Record reviews/findings and ledger compatibility; actual charges/cap/remaining, mandatory minimum/deficit/slack from existing native inventory/ledger evidence (`reconcile` writes; `capacity-proposal` is read-only when applicable; unknown shared capacity stays UNKNOWN). Record `merge-policy-check` RC/status and provider readback separately from local evidence. `PR_READY` RC2 is not merge authority; `CANDIDATE_READY` is local only. List CI/platform requirement and actual evidence, optional versus required missing, owner-deferred exception scope, owner decision pending/authorized separately, next blocker/action. Never infer hosted CI or macOS PASS; defer only explicit owner policy, preserve blockers and current evidence. Recheck drift before handoff. No new approval, ledger mutation or automatic merge from this summary.

## Adaptive Template

````markdown
## Summary

<!-- Mandatory: 1–3 concise sentences, cumulative outcome and why. -->

## Changes

<!-- Optional: cumulative behavioral impact by subsystem. -->
- **<Subsystem / Area>:** <behavioral outcome or contract impact>

## Bug Fixes

<!-- Optional: meaningful issue, proven cause, fix, regression check. -->
- **<Issue / Symptom>:** <root cause if established> -> <resolution and regression coverage>

## Performance

<!-- Optional: measured before/after only; never estimate. -->
- **<Metric / Path>:** <measured baseline> -> <measured result> (<scope/conditions>)

## Risks & Compatibility

<!-- Optional: compatibility, edge cases, security/operations. -->
- **Compatibility / Rollback:** <notes or impact>

## Migration

<!-- Optional: required adoption/upgrade steps. -->
- <required step or manual action>

## Testing

<!-- Optional: concise actual automated/manual validation. -->
- <concise summary of tests/checks executed against current code>

## Related Issues

<!-- Optional: issue links. -->
- Closes #<id>
````

## Optional PR Update Comment (Coalesced)

- Post **only** with explicit authorization and meaningful consolidated progress, never automatically per commit. Skip empty/redundant updates (unchanged scope or covered by replies); use only existing authorized, compatible publication capabilities.
- Summarize behavioral changes, relevant validation and risks without repeating description/replies; same tool-neutral rules.

````markdown
### Update (`<short range or milestone>`)

- **Progress:** <meaningful behavioral delta consolidated across recent commits>
- **Validation / Risks:** <concise check outcome when relevant; remaining risks or none>
````
