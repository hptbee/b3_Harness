# Shared code review & PR review output template (on-demand)

Single canonical output contract for **both** local `/b3-review` and GitHub PR `/b3-review #<id>` (summary comments and inline comments). Load **only** when rendering a review; never load into always-on sessions.

## Fixed vocabulary (strict — never improvise synonyms)

- **Severity (4 levels only):** `CRITICAL` | `HIGH` | `MEDIUM` | `LOW` (never substitute `Must/Should/Could/Nit`, `P0/P1/P2`, or `Blocker/Major/Minor`).
- **Confidence (separate from Severity):** `HIGH` | `MEDIUM` | `LOW`
- **Status:** `CONFIRMED` (reproduced/proven with concrete `file:line` + invariant evidence) | `SPECULATIVE` (unproven hypothesis — **chat-only**, never blocking and never posted externally).
- **Verdict:** `PASS` (`0` blocking `CONFIRMED` `CRITICAL`/`HIGH`/`MEDIUM` findings; all required checks `PASS`) | `CHANGES_NEEDED` (`>= 1` `CONFIRMED` `CRITICAL`/`HIGH`/`MEDIUM` finding) | `UNKNOWN / INCOMPLETE` (missing evidence, empty target, stale/moved SHA, or failed check).
- **GitHub review rules:** Default submission event is `COMMENT`. Reviews represent a verified snapshot of a pinned `HEAD` (`OPEN` + `HEAD` freshness and write/event authorization enforced).

## Publication & External Hygiene

- Post **only `CONFIRMED` findings**; omit `## Speculative / Questions for Author` unless concrete clarification questions exist (`SPECULATIVE` guesses stay chat-only).
- Anchor actionable findings inline whenever possible; keep summaries concise and focused on overall risk/verdict without duplicating inline finding bodies (`both` mode includes **`Reviewed commit:`** `<SHA>`, counts, verdict, cross-cutting risk, and any unanchorable findings with reasons; zero findings -> summary-only). Preserve `summary`/`inline`/`both`/`--draft` semantics and never silently downgrade failed inline publication.
- Across subsequent review rounds, compute verdict and severity counts from all current `CONFIRMED` findings before applying publication-only deduplication per [`thread-lifecycle.md`](../../pr-feedback/references/thread-lifecycle.md) §5 (preserving explicit `summary`-only discovery semantics).
- Separate internal reports from external PR communication: never expose internal orchestration, agent names, models, token usage, execution logs, local paths, `b3`/`B3` keywords, or a `Verification` section, never fabricate evidence, and never rewrite PR descriptions during review-only runs.

## Report template (local diff & PR chat / summary comment)

````markdown
## Review Summary

- **Verdict:** `PASS` | `CHANGES_NEEDED` | `UNKNOWN / INCOMPLETE`
- **Reviewed commit:** `<target_sha or working tree>` (`base <base_sha>`, `<XS|S|M|L|XL|XXL>`, risk `<LOW|MEDIUM|HIGH|CRITICAL>`, reviewed `<N>` files; excluded noise `<list or none>`)
- **Perspectives & Behavioral Coverage:** `<A..E applied>` | `<dim=VERIFIED|INSPECTED|N_A(reason)|UNVERIFIED; ...>` (per [`review-quality.md`](review-quality.md))
- **Severity Breakdown (CONFIRMED):** `CRITICAL: 0 | HIGH: 0 | MEDIUM: 0 | LOW: 0`
- **Notes:** <1–2 concise sentences on overall risk, health, remaining limits, or unanchorable blockers>

## Prior Findings (follow-up reviews only; omit on initial pass)

- `R001`: `RESOLVED` | `UNRESOLVED` (incomplete fix) | `NEW` (fix-induced regression / newly discovered) — <1-line live evidence>

## Findings (CONFIRMED)

| ID | Severity | Confidence | Category | Location | Issue & Evidence | Recommended Fix |
| --- | --- | --- | --- | --- | --- | --- |
| R001 | HIGH | HIGH | correctness | `path/to/file.ext:42` | <violated invariant + concrete evidence + sibling callers> | <minimal, verifiable fix> |

*(Omit table and state `None — 0 CONFIRMED findings across checked dimensions.` when zero confirmed defects exist; in PR `both` mode, include only unanchorable findings here.)*

## Speculative / Questions for Author

<!-- Chat-only for speculative concerns (non-blocking). Omit SPECULATIVE items when posting to GitHub PR. -->
- None (or `SPECULATIVE [CRITICAL|HIGH|MEDIUM|LOW] path/to/file.ext:line — <concern + check to confirm or refute>`).
````

## Canonical Inline Review Comment Format (`Files changed` tab)

Post **only `CONFIRMED`** evidence-backed findings using strictly `CRITICAL`, `HIGH`, `MEDIUM`, or `LOW`:

```markdown
**[HIGH] — <Short issue title>**

<Concise problem statement, violated invariant, and practical impact.>

**Suggested fix:** <Minimal actionable fix or alternative.>
```
