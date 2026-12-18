---
name: verification
description: Prove pass, fixes/loops, tests, or builds with executed evidence. Not for design-only talks or unexecuted tests.
---

# Verification

Verification is evidence. Assertion is not.

## When to use

- Claims that code, tests, builds, UX, or review passed; after implementation or a fix; failed tools; PASS / FAIL / UNKNOWN / INCOMPLETE decisions.

## When not to use

- Pure design/planning without a correctness claim, test authoring without execution (`testing-strategy`), or taxonomy questions.

## Procedure

1. **Name the claim & scope** in one sentence (behavior + acceptance criteria / paths).
   Discover native checks once; share assigned command, scope, inputs, resource constraints and relevant evidence. Run trivial checks inline when dispatch costs more.
2. **Choose strategy (`REUSE` | `LOCAL` | `BATCH` | `FULL`)** per `workflows/references/static-analysis.md` (run `b3 guard diff-scope` before accepting verification evidence; escalate to `FULL` whenever `recommended_verify_scope=full`—incl. behavioral instruction/contract edits, `.b3/` config/policy/hooks, or CI, independently of `XS`/`S`+`LOW`—or on unproven closure, cross-boundary impact, `CRITICAL` risk, manifests/configs, shared contracts, or mandatory CI):
   - **`REUSE`**: pass `--reuse-from <csv> [--scope full|scoped]` to `verify-run` or `verify-check --expected-cmd ... --expected-scope ... --relevant-paths <csv|ALL>` (`VERIFY_STALE`/`VERIFY_MISMATCH`/`VERIFY_SCOPE_MISMATCH`/`VERIFY_CORRUPT` fail closed).
   - **`LOCAL` / `BATCH` / `FULL`**: run `b3 guard verify-run` (`{RUN_DIR}/evidence/<slug>.verify` via `resolve-run`/`new-run`, `--relevant-paths` or `--scope full` `ALL`; `--timeout-ms` default `600000`, `0` unbounded) or direct tool if guards unavailable, running only conflict-free `SHARED_READ_ONLY` checks concurrently and applying scoped safe auto-fixes + `PREEXISTING_BASELINE` attribution per `workflows/references/static-analysis.md`.
3. **Reject proxies & map outcome:** `compiles`/`mtime != proof` (build green, file timestamps, or mock-only runs never prove runtime behavior). For perf/delta claims, run falsifiable baseline-vs-treatment comparisons under matched workload/env; missing baseline or confounds → `INCONCLUSIVE` (`UNKNOWN / INCOMPLETE`):
   - fresh executed or validated `REUSE` evidence supports claim on current tree → `PASS`
   - executed evidence contradicts claim → `FAIL`
   - missing/untrusted/stale/incomplete/timed-out/wrong-env/`INCONCLUSIVE` → `UNKNOWN / INCOMPLETE`
4. **After a fix**, re-run the evidence that would have caught the issue against current tree (`verify-run` / `verify-check`).
   Successful `verify-run` executes or validates reuse: skip immediate `verify-check` for the same command, scope and unchanged tree. Revalidate on later reuse, resume, changed inputs or a distinct required acceptance boundary.
5. **Report compactly:** claim, revision (`HEAD` + `tree_hash`/receipt), strategy (`REUSE|LOCAL|BATCH|FULL`), command, exit code, scope/AC coverage, `pending_shared_checks` (if any), log ref, and outcome. Do **not** upgrade unmeasured claims to `PASS`.

## Progressive disclosure

- Live app/API/UI/DB/worker probes: [`references/runtime-verification.md`](references/runtime-verification.md)
- Hard constraints: `rules/verification.md`
- Review-loop outcomes: `review-loop/strategy.md`
- Static analysis & baseline: `workflows/references/static-analysis.md`
- Context routing (on demand): `workflows/references/context-routing.md` (multi-file check discovery or `b3 guard context-cache` reuse; skip direct-known checks, never escalate into `/b3-ship`, commits, pushes, PR edits, or host config edits).

## Self-check

Report what ran, what did not, commands, results and outcome.

## Failure handling

- Missing tools/network or wrong environment → `UNKNOWN / INCOMPLETE` plus blocker.
- Flaky/inconclusive → rerun or incomplete; never claim success without evidence, even on request.
