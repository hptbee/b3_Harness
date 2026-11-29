---
name: testing-strategy
description: Use when deciding what to test, writing behavior/regression tests, or judging coverage risk. Not for mandatory TDD, running checks (verification), or visual-only QA.
---

# Testing strategy

Tests should catch the risk. Coverage theater and mock-only tests do not.

## When to use

- New behavior or bugfix that should not regress
- Asking “what tests belong here?”
- Reviewing whether tests could fail if the bug returned

## When not to use

- Declaring “tests passed” → `verification` (must run them)
- Debugging without a test question → `debugging`
- Full product implementation loop → `problem-solving`

Near miss: “add unit tests” without running them is this skill then verification.

## Procedure

1. **Name the risk** (behavior that must not silently break).
2. **Choose the cheapest honest test:**
   - Unit: pure logic, parsing, mapping
   - Integration: DB, HTTP, auth, EF queries
   - UI/e2e: user-visible contracts only
   - Performance: only if a budget or existing probe exists; do not invent flaky wall-clock tests for a guess
3. **Prefer a failing test first** for new behavior and reproduced bugs **when the harness exists**. If the code already exists (brownfield), add a test that would have failed, then fix — do not delete working code to satisfy ritual.
4. **Assert real behavior with independent expectations:** compute expected values from independent literals (never mirror/import prod calculation helpers); assert real outcomes, not mock call counts, unless the mock *is* the contract (e.g. outbound HTTP).
5. **Ban test padding & private trivia:** no render-only tests, mock-echo tests, test-only prod `destroy()`/reset hooks, or private trivia unless that *is* the contract. Unskip and run skipped tests (or prove the feature was removed) before deleting them.
6. **Mutation spot-check & run:** briefly invert/break critical logic to verify the test catches it, then run via `verification`. Unrun tests are not evidence.

## Progressive disclosure

- `references/test-quality.md` — good vs weak tests
- [`../verification/references/runtime-verification.md`](../verification/references/runtime-verification.md) — executing live UI/E2E/API/DB behavioral proof
- Rejected default: `research/rejected/reject-tdd-iron-law-default.md`

## Verification

Skill applied well when a named risk has a test that would fail if the bug returned, **or** INCOMPLETE with why tests could not be added/run.

## Failure handling

- No test runner → INCOMPLETE; do not invent a green suite
- Untestable blob → say so; smallest seam to make it testable, or mark gap
- Flakes → do not treat as PASS

## Provenance

ADAPT Superpowers TDD (red/green intent, honest tests). REJECT iron law. Tiki TDD skill: observe only.
