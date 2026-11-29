---
name: verification
description: Use when claiming work passes, finishing fixes/review loops, or confirming tests, builds, or behavior with executed evidence. Not for design-only discussion or writing tests without running them.
---

# Verification

Verification is evidence. Assertion is not.

## When to use

- Any claim that code, tests, builds, UX, or a review “passed”
- After implementation or a fix
- When a tool failed and someone wants to treat that as success
- When deciding PASS vs FAIL vs UNKNOWN / INCOMPLETE

## When not to use

- Pure design or planning with no claim of correctness-in-the-world
- Authoring a test that will be run later (writing ≠ running)
- Taxonomy questions (“what is a rule vs a skill?”)

Near miss: “add unit tests for this module” → testing/implementation work, then this skill when those tests are used as evidence. “Did CI pass?” → this skill.

## Procedure

1. **Name the claim & scope** in one sentence (behavior + acceptance criteria / paths).
2. **Choose strategy (`REUSE` | `LOCAL` | `BATCH` | `FULL`)** per `workflows/references/static-analysis.md` (least expensive safe check from risk, size, dependency/config closure, shared resources, and critical path—never size alone):
   - **`REUSE`**: pass `--reuse-from <csv>` to `verify-run` or validate via `verify-check --expected-cmd ... --expected-scope ... --relevant-paths <csv|ALL>`; reuse only when exact command (`command_sha256`), env (`env_hash`), scope (`full >= batch >= scoped`), path closure (`full` requires `ALL`), sources, manifests/configs, and repo state match (`VERIFY_STALE`/`VERIFY_MISMATCH`/`VERIFY_SCOPE_MISMATCH`/`VERIFY_CORRUPT` fail closed).
   - **`LOCAL`**: execute scoped check via `b3 guard verify-run` (writes `b3-verify-v1` at `.b3/ship/verify/<slug>.verify`) or direct tool if guards unavailable. List all inputs (manifests, lint/custom configs, scripts) in `--relevant-paths`, or omit (`ALL`) when closure is unproven. Run scoped safe auto-fixes before final `verify-run`; inspect exit-`0` warnings and skip only unrelated unchanged `PREEXISTING_BASELINE` findings.
   - **`BATCH` / `FULL`**: consolidate colliding shared checks at integration boundaries (`BATCH`, without coupling atomic commits or stalling critical paths), or run repo-wide (`FULL`: `--scope full`, `ALL` enforced) on unproven closure, cross-boundary impact, `CRITICAL` risk, or CI policy. Parallelize independent checks only when conflict-free (`SHARED_READ_ONLY`).
3. **Map result to outcome:**
   - fresh executed or validated `REUSE` evidence supports claim on current tree → `PASS`
   - executed evidence contradicts claim → `FAIL`
   - missing/untrusted/stale/incomplete/timed-out/wrong-env → `UNKNOWN / INCOMPLETE`
4. **After a fix**, re-run the evidence that would have caught the issue against current tree (`verify-run` / `verify-check`).
5. **Report compactly:** claim, revision (`HEAD` + `tree_hash`/receipt), strategy (`REUSE|LOCAL|BATCH|FULL`), command, exit code, scope/AC coverage, `pending_shared_checks` (if any), log ref, and outcome. Do **not** upgrade unmeasured claims to `PASS`.

## Progressive disclosure

- Hard constraints: `rules/verification.md`
- Review-loop use of outcomes: `review-loop/strategy.md`
- Static analysis & baseline attribution: `workflows/references/static-analysis.md`

## Verification of this skill

This skill is applied correctly when the write-up lists what ran, what did not, and the outcome label. A summary with no commands, no results, and a success claim is a failed use of the skill.

## Failure handling

- No test runner / no browser / no network → `UNKNOWN / INCOMPLETE` plus the blocker
- Flaky or inconclusive run → do not call PASS; rerun or mark incomplete
- Wrong environment (cannot exercise the change) → incomplete, not a skip disguised as success
- User asks to “just say it works” → refuse; report the actual outcome
