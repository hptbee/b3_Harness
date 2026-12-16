# Shared code review & PR review output template (on-demand)

Single canonical output contract for **both** local `/b3-review` and GitHub PR `/b3-review #<id>` (chat reports and GitHub summary comments). Load **only** when rendering a review; never load into always-on sessions.

## Fixed vocabulary (strict — never improvise synonyms)

- **Severity (4 levels only):** `CRITICAL` | `HIGH` | `MEDIUM` | `LOW`
  - **Never** substitute `Must/Should/Could/Nit`, `P0/P1/P2`, `Blocker/Major/Minor`, or ad-hoc labels.
- **Confidence (separate from Severity):** `HIGH` | `MEDIUM` | `LOW`
- **Status:** `CONFIRMED` (reproduced/proven with concrete `file:line` + invariant evidence) | `SPECULATIVE` (unproven/hypothesis supporting full `CRITICAL | HIGH | MEDIUM | LOW` severity — **chat-only**, never blocking until confirmed and never posted as a PR finding)
- **Verdict:** `PASS` | `CHANGES_NEEDED` | `UNKNOWN / INCOMPLETE`
  - `CHANGES_NEEDED`: at least one `CONFIRMED` finding with severity `CRITICAL`, `HIGH`, or `MEDIUM`.
  - `PASS`: `0` blocking `CONFIRMED` findings (`LOW` does not block `PASS`) and all required checks `PASS`.
  - `UNKNOWN / INCOMPLETE`: missing required evidence, empty target, or failed tool/check (never `PASS`).
  - GitHub submission event defaults to `COMMENT` per [`github-pr-review.md`](github-pr-review.md) unless explicitly instructed otherwise by the user.

## Report template (local diff & PR chat / summary comment)

When posting to a GitHub PR after user confirmation, include **only `CONFIRMED` findings**, omit `## Speculative / Questions for Author` (`SPECULATIVE` items stay in chat only), keep prose tool-neutral (no internal orchestration logs, brand keywords, or unverified claims), and omit full inline finding bodies when posting in `both` mode (counts, verdict, cross-cutting risks, and unanchorable fallback only). Include executed verification facts only when checks were actually run.

````markdown
## Review Summary

- **Verdict:** `PASS` | `CHANGES_NEEDED` | `UNKNOWN / INCOMPLETE`
- **Target / Scope:** `<local diff/branch or PR #id>` (`<XS|S|M|L|XL|XXL>`, risk `<LOW|MEDIUM|HIGH|CRITICAL>`, base `<base_sha>`, target `<target_sha or working tree identity>`, reviewed `<N>` files; excluded noise `<list or none>`)
- **Reviewed commit:** `<target_sha>` *(required for PR summary comments)*
- **Severity Breakdown (CONFIRMED):** `CRITICAL: 0 | HIGH: 0 | MEDIUM: 0 | LOW: 0`
- **Verification:** `<executed command(s) + observed outcome/scope, or UNKNOWN / INCOMPLETE if skipped/failed>`
- **Notes:** <1–2 sentences summarizing key risk, overall health, or blocker>

## Findings (CONFIRMED)

| ID | Severity | Confidence | Category | Location | Issue & Evidence | Recommended Fix |
| --- | --- | --- | --- | --- | --- | --- |
| R001 | HIGH | HIGH | correctness | `path/to/file.ext:42` | <violated invariant + concrete evidence + sibling caller check> | <minimal, verifiable fix> |

*(If zero confirmed defects: replace table with `None — 0 CONFIRMED findings across checked dimensions.`)*

## Speculative / Questions for Author

<!-- Chat-only for speculative concerns (non-blocking). Omit SPECULATIVE items when posting to GitHub PR. -->
- None (or `SPECULATIVE [CRITICAL|HIGH|MEDIUM|LOW] path/to/file.ext:line — <concern + what check would confirm or refute>`).
````

## Inline GitHub PR comment contract (`Files changed` tab)

Publish actionable `CONFIRMED` findings via [`skills/engineering/pr-feedback/SKILL.md`](../../pr-feedback/SKILL.md) (`b3 pr comment`, default `both`):
- **Placement & fallback:** Prefer inline diff comments whenever the finding has a valid `RIGHT`/`LEFT` anchor in the current diff; route cross-cutting or unanchorable findings to the summary comment with explicit reasons.
- **No duplication & stable identity:** Never duplicate inline findings in the summary. Assign a stable `finding_id` (e.g., `R001`) preserved across subsequent review rounds so still-open inline findings are deduplicated rather than re-posted.
- **Canonical inline format (`finding_id` included when applicable):**

````markdown
**[R001 · HIGH] — <Short issue title>**

<Concrete evidence, violated invariant, and affected location.>

**Impact:** <Practical behavioral, security, or correctness impact.>

**Suggested fix:** <Minimal actionable correction.>
````
