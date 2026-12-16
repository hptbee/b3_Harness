# Pull request / merge description template (on-demand)

Load **only** when rendering a branch handoff or pull request description. Never load into always-on sessions.

## Communication Boundaries & Rules

- Keep four external surfaces distinct: **PR Description** = cumulative current scope (`git diff <base>...<HEAD>`); **PR Update Comment** = optional coalesced incremental progress; **PR Review Comment** = verified findings ([`review-template.md`](../../skills/engineering/code-review/references/review-template.md)); **PR Reply** = individual feedback thread response ([`reply-template.md`](../../skills/engineering/pr-feedback/references/reply-template.md)).
- Render PR descriptions locally to `{RUN_DIR}/pr-body.md` (or a temporary file deleted immediately after when no run directory exists; never dirty the working tree). Local/non-GitHub repos stop here.
- Update a remote PR (`gh pr create` / `gh pr edit --body-file`) **only** when explicitly authorized and meaningful changes exist. Before editing an existing PR, read its latest remote description, preserve human-authored and unknown-ownership content, reconcile against current cumulative scope, remove or update stale generated validation/testing claims, and skip no-op edits when unchanged. Review-only and reply-only operations must not rewrite PR descriptions.
- Keep external PR text strictly separate from internal reports: tool-neutral (never mention `b3`/`B3`, orchestration, agent names, models, token usage, execution logs, local paths, or a `Verification` section) and never fabricate root causes, metrics, or test results.
- Describe the cumulative PR scope from merge-base to pinned `HEAD` (`git diff <base>...<HEAD>` — excluding independent base-branch changes), grouped by functionality/subsystem rather than file-by-file recaps or commit logs, consolidating multi-commit work on the same issue and removing obsolete descriptions of reverted changes. Reuse existing evidence rather than repeating full-diff analysis.
- Prefer a target repository's own PR template and conventions when present. Prefer concise behavioral outcomes and practical impact proportional to complexity and risk; omit empty sections and boilerplate. Only **Summary** is mandatory unless the target repo requires more.

## Adaptive Template

````markdown
## Summary

<!-- Mandatory (1–3 concise sentences): cumulative merge-base...HEAD outcome and why it matters. -->

## Changes

<!-- Optional: group behavioral outcomes and practical impact by functionality/subsystem across <base>...<HEAD>. -->
- **<Subsystem / Area>:** <behavioral outcome or contract impact>

## Bug Fixes

<!-- Optional: include only for meaningful bug fixes. State issue, established root cause (never guess), fix, and regression test/check. -->
- **<Issue / Symptom>:** <root cause if established> -> <resolution and regression coverage>

## Performance

<!-- Optional: include ONLY measured before/after benchmarks or metrics; never estimate. -->
- **<Metric / Path>:** <measured baseline> -> <measured result> (<scope/conditions>)

## Risks & Compatibility

<!-- Optional: backward compatibility, behavioral edge cases, or security/operational impact. -->
- **Compatibility / Rollback:** <notes or impact>

## Migration

<!-- Optional: schema, config, CLI, or rollout/upgrade steps required by adopters. -->
- <required step or manual action>

## Testing

<!-- Optional: concise high-level summary of automated/manual validation; no raw logs, paths, or `Verification` headers. -->
- <concise summary of tests/checks executed against current code>

## Related Issues

<!-- Optional: tracking/closing references. -->
- Closes #<id>
````

## Optional PR Update Comment (Coalesced)

- Post **only** when explicitly authorized and meaningful incremental progress exists across consolidated commits/commands — never post automatically after each commit, skip empty/redundant updates (including when existing replies already cover all meaningful changes or scope is unchanged), and reuse existing authorized publication capabilities only where compatible with their current contracts (no new publication mechanisms).
- Summarize meaningful behavioral changes, concise verification outcomes when relevant, and remaining risks without repeating the PR description or existing thread replies. Follow the same tool-neutral hygiene rules above.

````markdown
### Update (`<short range or milestone>`)

- **Progress:** <meaningful behavioral delta consolidated across recent commits>
- **Validation / Risks:** <concise check outcome when relevant; remaining risks or none>
````
