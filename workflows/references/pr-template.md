# Pull request / merge description template (on-demand)

Load **only** when rendering a branch handoff or pull request description. Never load into always-on sessions.

## Usage & Rules

- Render locally to `{RUN_DIR}/pr-body.md` (or a temporary file deleted immediately after when no run directory exists; never dirty the working tree). Local/non-GitHub repos stop here.
- Update a remote PR (`gh pr create` / `gh pr edit --body-file`) **only** when explicitly authorized and meaningful changes exist; skip no-op updates on unchanged scope. Review-only and reply-only operations must not rewrite PR descriptions.
- Keep external PR text strictly separate from internal reports: tool-neutral (never mention `b3`/`B3`, orchestration, agent names, models, token usage, execution logs, local paths, or a `Verification` section) and never fabricate root causes, metrics, or test results.
- Describe the cumulative PR scope (`base..HEAD`) grouped by functionality/subsystem, consolidating multi-commit work on the same issue, removing obsolete descriptions of reverted changes, and avoiding commit-by-commit logs. Reuse existing evidence rather than repeating full-diff analysis.
- Prefer a target repository's own PR template and conventions when present; when editing an existing PR, preserve human-authored context. Keep descriptions concise, natural, and proportional to complexity/risk; omit empty sections and boilerplate. Only **Summary** is mandatory unless the target repo requires more.

## Adaptive Template

````markdown
## Summary

<!-- Mandatory (1–3 concise sentences): cumulative scope and why it matters. -->

## Changes

<!-- Optional: group by functionality/subsystem across base..HEAD. -->
- **<Subsystem / Area>:** <concrete behavior or contract change>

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
