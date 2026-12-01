---
name: debugging
description: Use when a bug, test failure, or regression needs root-cause diagnosis before patching. Not for greenfield features, diff reviews, or claiming tests passed.
---

# Debugging

Find the cause before changing code; do not patch symptoms.

## When to use

- Failures, flakes, unclear test failures, hangs, or leaks

## When not to use

- Implementing a new feature with a clear spec → `problem-solving` / `planning`
- Reviewing an existing PR → `code-review`
- “Does this work?” after a known fix → `verification`

A known reproduction still requires confirming cause and naming the broken invariant before patching.

## Procedure

1. **Reproduce** with exact steps and capture inputs, environment, and observed output (never patch folklore if un-reproducible). Bisect flaky test polluters and history regressions (`git bisect`); replace fixed sleeps with bounded condition-based waits.
2. **Read failure & trace backward:** read the error, full stack, and boundary logs; trace backward from symptom to bad-value origin before changing code.
3. **Deterministic diagnostics first:** compare recent diff, config, deps, env, and inputs between working and failing runs; use logs, stack traces, bisect, and targeted probes before broad LLM investigation. Do not repeat an unsuccessful command unless inputs changed or new evidence makes the repeat informative.
4. **Locate broken boundary & invariant:** read targets directly or load `workflows/references/context-routing.md` on demand (native fallback on MCP failure). Use boundary logs/probes as needed; name the **broken invariant** before patching.
5. **Hypotheses & scouts:** rank “X causes Y because invariant Z breaks” candidates by evidence and falsification cost; run the cheapest distinguishing check first. Share the reproduction, diagnostics, and ruled-out hypotheses with any scouts. For multi-boundary or ambiguous failures, dispatch independent `SHARED_READ_ONLY` scouts (`workflows/references/dispatch-naming.md`) only when their checks are safe to run concurrently; stop redundant work as soon as evidence establishes the cause. Serialize checks that share mutable state or otherwise interfere.
6. **Fix cause + defense-in-depth + bug-class sweep:** serialize conflicting edits, apply the smallest root-cause patch restoring the invariant, and add a defense-in-depth invariant guard at the validated boundary (never silent fallback masks). Inspect **affected callers and sibling entry points** sharing that broken invariant within scope (no speculative repo scans or drive-by refactors).
7. **Verify & anti-symptom check:** add/update a **regression test** (or exact repro probe if no harness exists), verify the invariant holds (no error-swallowing or relaxed assertions), and confirm via `verification` skill (serialize `b3 guard verify-run` for non-trivial fixes).

Record disproved hypotheses and their evidence; diagnostic hypothesis checks do not count as fix attempts. Stop after **3 failed fix attempts** (changes intended to fix the bug that fail verification): stop stacking patches and escalate to architecture/design re-investigation or report `INCOMPLETE`/`BLOCKED`.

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
