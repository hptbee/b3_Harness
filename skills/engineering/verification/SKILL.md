---
name: verification
description: Use when claiming pass, finishing fixes/loops, or proving tests/builds/behavior with executed evidence. Not for design-only talks or unexecuted tests.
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
2. **Choose strategy (`REUSE` | `LOCAL` | `BATCH` | `FULL`)** per `workflows/references/static-analysis.md` (least expensive safe check from risk, size, closure, shared state, and critical path—never size alone):
   - **`REUSE`**: pass `--reuse-from <csv>` to `verify-run` or `verify-check --expected-cmd ... --expected-scope ... --relevant-paths <csv|ALL>`; reuse only when exact command/env/scope/closure/tree match per `static-analysis.md` (`VERIFY_STALE`/`VERIFY_MISMATCH`/`VERIFY_SCOPE_MISMATCH`/`VERIFY_CORRUPT` fail closed).
   - **`LOCAL`**: run scoped check via `b3 guard verify-run` (writes `{RUN_DIR}/evidence/<slug>.verify` via `b3 guard resolve-run`/`new-run`; binds pre-execution inputs, defaults `--timeout-ms 600000` with `0` for unbounded, and redacts compact failure output) or direct tool if guards unavailable. List inputs in `--relevant-paths` or omit (`ALL`) when closure is unproven. Run scoped safe auto-fixes before final `verify-run`; skip only unrelated unchanged `PREEXISTING_BASELINE` findings.
   - **`BATCH` / `FULL`**: consolidate colliding shared checks at integration boundaries (`BATCH`, without coupling atomic commits or stalling critical paths), or run repo-wide (`FULL`: `--scope full`, `ALL` enforced) on unproven closure, cross-boundary impact, `CRITICAL` risk, or CI policy. Parallelize only conflict-free `SHARED_READ_ONLY` checks.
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

## Self-check

Report what ran, what did not, commands, results and outcome.

## Failure handling

- Missing tools/network or wrong environment → `UNKNOWN / INCOMPLETE` plus blocker.
- Flaky/inconclusive → rerun or incomplete; never claim success without evidence, even on request.
