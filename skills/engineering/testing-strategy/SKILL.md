---
name: testing-strategy
description: "Choose what to test, write behavior/regression tests, judge coverage risk. Not TDD ritual, running checks, or visual QA."
---

# Testing strategy

Tests must catch the named risk with independent expectations. Coverage theater and mock-echo tests do not.

## When to use / not use

- **Use:** new behavior, bugfix regressions, refactoring characterization, choosing test level/sensitivity, judging whether tests detect real defects.
- **Not:** declaring checks passed (`verification`), root-cause diagnosis (`debugging`), full build loop (`problem-solving`).

## Adaptive Test-First Selection

Define expected outcomes **independently from production logic** before coding meaningful behavioral changes (no ritual deletion of working code):

| Task Kind | Primary Test Design |
| --- | --- |
| Bug fix | Confirm root cause + repro; capture input, target, expected failure signature; confirm RED for intended reason -> GREEN for same behavior (broken import, missing tool, timeout, or missed selector != RED; report unreproduced failures honestly); keep positive controls |
| New business logic | Exercise one observable behavior through a real boundary; positive, negative, boundary, and interacting rule cases |
| Refactoring | Characterize before and after, including unchanged consumers; prove consumer/contract equivalence after edit |
| API / schema | Request/response contract, consumer compatibility, validation & error shapes (`400`/`401`/`403`/`404`/`409`/`422`) |
| State machine | Valid & invalid transitions, recovery, repeated-op idempotency, invariants across op sequences |
| Concurrency / ownership | Isolation, conflicting vs non-conflicting ops; deterministic sync barriers (avoid arbitrary `sleep`) |
| Frontend | User-visible behavior across `loading|empty|error|success`, interactions, a11y, responsive when applicable |
| Config / tooling | Defaults, overrides, invalid config, actual activation paths, applicable host/platform differences |

## Procedure

1. **Name the risk** and pick the cheapest honest level (unit -> integration -> UI/E2E -> bounded perf probe with budget).
2. **Establish 4 required properties** (per [`references/test-quality.md`](references/test-quality.md)): protected behavior, independent expected results (hardcoded domain literals, never mirrored prod helpers), observable outcomes, and a specific failure the test catches.
3. **Avoid weak padding & bloated fixtures:** no mock-echo/call-count-only, render-only, unjustified snapshots, private trivia, test-only prod hooks, weakened assertions, or blind skip deletion. Reuse existing fixtures/helpers, parameterize equivalent variants, and keep small independent regression scenarios instead of growing giant tests or premature test infrastructure (never weaken assertions/coverage to cut LOC).
4. **Verify failure reason & sensitivity:** confirm failures happen for the **intended** reason. For critical decision logic, verify sensitivity via known-bad baseline, negative control, condition inversion, boundary substitution, or isolated mutation spot-check (never leave temporary mutations in the candidate). Consider opt-in targeted mutation or property-based testing per [`references/test-quality.md`](references/test-quality.md).
5. **Run via `verification`** (unrun tests != evidence; no test runner -> `UNKNOWN / INCOMPLETE` with strongest honest alternative).

## Progressive disclosure

- [`references/test-quality.md`](references/test-quality.md) — anti-patterns, sensitivity, targeted mutation & property-based guidance
- [`../verification/references/runtime-verification.md`](../verification/references/runtime-verification.md) — live UI/E2E/API/DB probes
- Rejected default: `research/rejected/reject-tdd-iron-law-default.md`
