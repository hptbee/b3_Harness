# PR Thread Reply Templates

Concise, natural US English direct replies to existing PR review threads and general PR comments. Keep all posted PR prose tool-neutral: never include internal orchestration chatter, agent role names, brand keywords, or unverified claims.

Canonical severity vocabulary (`CRITICAL`, `HIGH`, `MEDIUM`, `LOW`), verdicts (`PASS`, `CHANGES_NEEDED`, `UNKNOWN / INCOMPLETE`), **Inline Review Comment**, and **Review Summary** formats live in [`skills/engineering/code-review/references/review-template.md`](../../code-review/references/review-template.md). **PR Description** and **PR Update Comment** templates live in [`workflows/references/pr-template.md`](../../../../workflows/references/pr-template.md). Never repeat inline findings across rounds or duplicate PR descriptions in update comments.

---

## PR Thread Reply Statuses

Never report a finding as fixed without validating the correction against code and executed checks. Cite relevant commit SHAs and executed verification when available; respect [`thread-lifecycle.md`](thread-lifecycle.md) resolution and authorization gates.

### Reply — Fixed (`--status fixed`)

```markdown
Fixed in `<commit SHA>`. <Concise explanation of the resolution and invariant preserved.>

<Executed regression coverage or verification result, when available.>
```

### Reply — Partially Fixed (`--status partially-fixed`; leave thread open)

```markdown
Partially fixed in `<commit SHA>`. <What is resolved now and what remains open.>

<Remaining verification or follow-up needed before resolution.>
```

### Reply — Already Addressed (`--status already-addressed`)

```markdown
Already addressed in `<commit SHA or current code location>`.

<Brief supporting evidence from current code and executed checks.>
```

### Reply — Disagreed (`--status disagreed`; leave thread open)

```markdown
Checked `<relevant implementation or contract>` and kept the current behavior.

<Concise technical explanation supported by code/contract evidence.>
```

### Reply — Deferred (`--status deferred`; leave thread open)

```markdown
Deferred to a follow-up change outside this PR's scope.

<What was verified to remain safe now and why the deferral is tracked separately.>
```

### Reply — Needs Clarification (`--status needs-clarification`; leave thread open)

```markdown
Could you clarify `<specific expected behavior or constraint>`?

<Brief explanation of the ambiguity or contract tradeoff.>
```

> **Lifecycle mappings (`thread-lifecycle.md` §2):** Confirmed duplicate root causes use **Fixed** (referencing the primary resolved thread/`DUPLICATE_FIXED` when eligible) or **Already addressed**; governance/permission blockers outside current control use **Deferred** or **Needs clarification** with explicit blocker context (leaving the thread open).

---

## General PR Comment Reference & Idempotency Marker (Adapter-Managed)

- When replying to a top-level general PR comment (`general_comment`), prepend a concise permalink/reference line (`> Replying to [comment #<id>](<html_url>)`) unless already cited.
- The SCM adapter appends an operation-identity HTML comment (`<!-- pr-key:<key>;op=<16hex> -->`) on replies and comments for actor-scoped deduplication and collision detection.
