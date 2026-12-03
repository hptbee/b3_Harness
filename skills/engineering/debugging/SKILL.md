---
name: debugging
description: "Root-cause diagnosis for bugs, test failures, or regressions before patching. Not greenfield features, diff review, or verify-only."
---

# Debugging

Find the cause before changing code; do not patch symptoms.

## When to use / not use

- **Use:** failures, flakes, unclear test failures, hangs, or leaks. A known repro still requires confirming cause and naming the broken invariant before patching.
- **Not for:** new features with a clear spec (`problem-solving`/`planning`), PR review (`code-review`), or post-fix checks (`verification`).

## Procedure

1. **Reproduce** with exact steps and capture inputs, environment, and observed output (never patch folklore if un-reproducible). Bisect flaky test polluters and regressions (`git bisect`); replace fixed sleeps with bounded condition-based waits.
2. **Read failure & trace backward:** read the error, full stack, and boundary logs; trace backward from symptom to bad-value origin before editing.
3. **Deterministic diagnostics first:** compare recent diff, config, deps, env, and inputs between working and failing runs; use logs, stacks, bisect, and targeted probes before broad LLM investigation. Do not repeat an unsuccessful command unless inputs changed or new evidence makes it informative.
4. **Locate broken boundary & invariant:** read targets directly or load `workflows/references/context-routing.md` on demand (native fallback on MCP failure). Use boundary logs/probes as needed; name the **broken invariant** before patching.
5. **Hypotheses & scouts:** rank “X causes Y because invariant Z breaks” candidates by evidence and falsification cost; run the cheapest distinguishing check first. Share the reproduction, diagnostics, and ruled-out hypotheses with any scouts. For multi-boundary or ambiguous failures, dispatch independent `SHARED_READ_ONLY` scouts (`workflows/references/dispatch-naming.md`) only when their checks are safe to run concurrently; stop redundant work once evidence establishes the cause. Serialize checks sharing mutable state or interfering.
6. **Fix cause + defense-in-depth + bug-class sweep:** serialize conflicting edits, apply the smallest root-cause patch restoring the invariant, and add a defense-in-depth guard at the validated boundary (never silent fallback masks). Inspect **affected callers and sibling entry points** sharing that broken invariant in scope (no speculative scans or drive-by refactors).
7. **Verify & anti-symptom check:** add/update a **regression test** (or exact repro probe if no harness exists), verify the invariant holds (no error-swallowing or relaxed assertions), and confirm via `verification` (serialize `b3 guard verify-run` for non-trivial fixes).

Record disproved hypotheses and evidence; diagnostic hypothesis checks do not count as fix attempts. Stop after **3 failed fix attempts** (changes intended to fix the bug that fail verification): stop stacking patches and escalate to architecture/design re-investigation or report `INCOMPLETE`/`BLOCKED`.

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
