---
name: debugging
description: "Root-cause diagnosis for bugs, test failures, or regressions before patching. Not greenfield features, diff review, or verify-only."
---

# Debugging

Find the cause before changing code; do not patch symptoms.

## When to use / not use

- **Use:** failures, flakes, unclear test failures, hangs, or leaks. A known repro still requires confirming cause and naming the broken invariant before patching.
- **Not for:** new features with a clear spec (`problem-solving`/`planning`), PR review (`code-review`), or post-fix checks (`verification`).

## Diagnosis and fix

- **Required before editing.** Reproduce the failure and record inputs, environment, observed output and the broken invariant. Isolate the root cause with evidence ruling out plausible alternatives. If reproduction fails, report the gap and keep speculative fixes out.
- **Choose diagnostics by uncertainty.** Start with the smallest relevant observation. Use logs, stacks, diffs, config, dependency/environment comparisons, bisect and targeted probes. Use bounded condition-based waits for flakes. Repeat a failed diagnostic only when inputs or evidence change. Read known targets directly and use context routing on demand.
- **Share evidence.** Pass the reproduction, diagnostics, and ruled-out hypotheses to any scoped scouts. Use independent `SHARED_READ_ONLY` scouts only when checks are safe to run concurrently. Serialize shared-state checks and stop redundant work once the cause is established.

- **Fix cause and check siblings.** serialize conflicting edits, apply the smallest root-cause patch restoring the invariant at its authoritative decision point (prefer removing conflicting logic over adding exceptions or speculative/demonstrably redundant defensive layers; preserve justified guards for correctness, security, concurrency, recovery, lifecycle transitions, TOCTOU, trust boundaries, or distinct lifecycle validation points; never silent fallback masks). Inspect **affected callers and sibling entry points** sharing that broken invariant in scope (no speculative scans or drive-by refactors).
- **Verify against the reproduction.** add/update a **regression test** reusing existing fixtures/helpers (capture input, target, expected failure signature; confirm RED for the intended reason -> GREEN for the same behavior when reproducible—broken import, missing tool, timeout, or missed selector != RED; report unreproduced failures honestly), rerun the failing case plus the smallest related regression/valid control, verify the invariant holds (no error-swallowing or relaxed assertions), and confirm via `verification` (serialize `b3 guard verify-run` for non-trivial fixes). On `HIGH`/`CRITICAL` diffs (`b3 guard diff-scope`), also require `mechanical-check` and one fresh independent `b3-reviewer` (plus triggered specialists; report `SINGLE_AGENT_LIMIT` and `INCOMPLETE` if unavailable) before declaring `PASS`. Keep work within debugging scope (never nest Ship or start a review loop).

Record disproved hypotheses and evidence; diagnostic hypothesis checks do not count as fix attempts. Stop after **3 failed fix attempts** (bug-fix patches failing verification): stop stacking patches and escalate to architecture/design re-investigation or report `INCOMPLETE`/`BLOCKED`.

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
