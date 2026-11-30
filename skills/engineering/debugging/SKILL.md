---
name: debugging
description: Use when a bug, test failure, or regression needs root-cause diagnosis before patching. Not for greenfield features, diff reviews, or claiming tests passed.
---

# Debugging

Find the cause before changing code. Symptom patches without a cause are not a solution.

Adapted from Superpowers systematic debugging (phases, evidence, one hypothesis) without TDD iron-law or host-specific sub-skills.

## When to use

- Failures, flakes, “it broke after deploy”
- Tests fail and the cause is unclear
- Performance that looks like a bug (hangs, leaks) until proven otherwise

## When not to use

- Implementing a new feature with a clear spec → `problem-solving` / `planning`
- Reviewing an existing PR → `code-review`
- “Does this work?” after a known fix → `verification`

Near miss: “fix this bug” with a known reproduction still **starts here** to name the broken invariant and confirm cause before patching.

## Procedure

1. **Reproduce** with exact steps (never patch folklore if un-reproducible). Isolate order-dependent/flaky test polluters via 1-by-1 test bisection; trace history regressions via `git bisect`. Replace fixed `sleep` hacks with condition-based waiting (poll/event on target state with bounded timeout).
2. **Read failure & trace backward:** read error, full stack, and boundary logs completely; trace the call stack **backward** from symptom to bad-value origin before changing code.
3. **Working-vs-broken matrix:** compare recent diff, config, deps, env, and inputs between working and failing runs.
4. **Locate broken boundary & invariant:** after repro/logs/matrix, read targets directly or load `workflows/references/context-routing.md` on demand (optional `serena`/`codebase-memory`; native fallback on MCP failure). Add boundary logs/probes if needed to pinpoint the failing boundary and name the **explicit broken invariant** before patching.
5. **Parallel hypothesis & boundary scouts:** “X causes Y because invariant Z breaks.” Run the cheapest distinguishing check inline on single-cause bugs; on multi-boundary or ambiguous failures, dispatch concurrent `SHARED_READ_ONLY` scouts (`workflows/references/dispatch-naming.md`) and cancel redundant scouts once evidence isolates root cause.
6. **Fix cause + defense-in-depth + bug-class sweep:** serialize conflicting edits, apply the smallest root-cause patch restoring the invariant, and add a defense-in-depth invariant guard at the validated boundary (never silent fallback masks). Inspect **affected callers and sibling entry points** sharing that broken invariant within scope (no speculative repo scans or drive-by refactors).
7. **Verify & anti-symptom check:** add/update a **regression test** (or exact repro probe if no harness exists), verify the invariant holds (no error-swallowing or relaxed assertions), and confirm via `verification` skill (serialize `b3 guard verify-run` for non-trivial fixes).

Stop after **3 failed fix attempts**: record each disproved hypothesis + observed evidence, stop stacking patches, and escalate to architecture/design re-investigation or report `INCOMPLETE`/`BLOCKED`.

## Progressive disclosure

- Context routing (on demand): `workflows/references/context-routing.md`
- Verification outcomes: `skills/engineering/verification/SKILL.md`
- Full loop: `review-loop/strategy.md` (not this skill)

## Verification

Done when the original failure is reproduced as gone **or** the leftover is `UNKNOWN / INCOMPLETE` with what was not run.

## Failure handling

- Cannot reproduce → INCOMPLETE; do not ship a speculative fix as success
- Tools missing → INCOMPLETE
- Looks like a test bug → prove it; do not invert the assertion to go green

## Provenance

ADAPT obra/superpowers systematic-debugging. B3: verification labels, no mandatory failing-test-first.
