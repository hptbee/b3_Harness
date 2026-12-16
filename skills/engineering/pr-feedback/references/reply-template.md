# PR Feedback Reply Templates

Concise, natural US English templates for individual PR feedback threads.

## Rules & External Hygiene

- A reply addresses **one specific feedback thread** — never rewrite PR descriptions during reply-only operations.
- Be concise, specific to the original comment and current code, technically accurate, and evidence-based. Omit generic acknowledgments ("Thanks for catching this!", "Good point!"), filler, and empty placeholders.
- Cite actual verified commit SHAs when useful; never fabricate SHAs, root causes, or test results.
- Keep internal reports separate from external PR comments: tool-neutral (never expose `b3`/`B3` keywords, internal orchestration, agent names, models, token usage, execution logs, local paths, or a `Verification` section).

---

## Reply Categories

### Fixed
```markdown
Fixed in `<commit SHA>`.

<Concise explanation of the change and current behavior.>
```

### Partially Fixed
*(Keep thread open — not eligible for resolution.)*
```markdown
Partially addressed in `<commit SHA or current reference>`: <what is fixed>.

Remaining: <what still needs work or follow-up>.
```

### Already Fixed
```markdown
Already addressed in `<commit SHA or current file/symbol reference>`.

<Brief evidence showing how the current code satisfies the point.>
```

### Deferred
*(Keep thread open — not eligible for resolution.)*
```markdown
Deferred: <concise technical rationale and remaining work>.

<Optional reference to an existing follow-up issue only when it actually exists.>
```

### Disagreement
```markdown
Checked `<relevant implementation, caller, or contract>`: <concise technical explanation supported by concrete evidence>.

<Optional clarification or recommended alternative.>
```

### Clarification
```markdown
Could you clarify `<specific expected behavior or constraint>`?

<Brief note on the ambiguity or contract tradeoff.>
```

### Duplicate
```markdown
Tracked with `<primary thread or root-cause reference>` (`<commit SHA or current status>`).

<Brief confirmation that this shares the same root cause.>
```

### Blocked
```markdown
Blocked on `<specific missing permission, check, external dependency, or decision>`.

<What was checked and what is needed to unblock.>
```

---

## PR Review Comments & Summaries (`b3-pr-comment`, `b3-review --post`)

Inline comment formatting, fixed severity/verdict vocabulary, **`Reviewed commit:`** metadata, `both`-mode summary non-duplication, and no-silent-downgrade rules live canonically in [`skills/engineering/code-review/references/review-template.md`](../../code-review/references/review-template.md).

---

## General PR Comment Reference & Idempotency Marker (Adapter-Managed)

- When replying to a top-level general PR comment (`general_comment`), prepend `> Replying to [comment #<id>](<html_url>)` unless the reply already links it.
- The SCM adapter appends a trailing HTML marker (`<!-- pr-key:<key>;op=<16hex> -->`) for actor-scoped deduplication and collision checks without affecting rendered Markdown.
