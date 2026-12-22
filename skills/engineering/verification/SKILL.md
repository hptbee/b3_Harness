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

1. **Name claim & scope** (behavior + ACs/paths); discover checks once and share cmd, scope, inputs, evidence (trivial checks inline).
2. **Strategy (`REUSE` | `LOCAL` | `BATCH` | `FULL`)** per `workflows/references/static-analysis.md` (matching `review-inventory` or `b3 guard diff-scope` before accepting; `diff-scope --prev-sha` on delta/unmatched inputs; `FULL` on `recommended_verify_scope=full`—instructions, contracts, `.b3/`, CI, even `XS`/`S`+`LOW`—unproven closure, cross-boundary, `CRITICAL`, manifests/configs):
   - **`REUSE`**: `--reuse-from <csv> [--scope full|scoped]` on `verify-run` or `verify-check --expected-cmd ... --expected-scope ... --relevant-paths <csv|ALL>` (`VERIFY_STALE`/`VERIFY_MISMATCH`/`VERIFY_SCOPE_MISMATCH`/`VERIFY_CORRUPT` fail closed).
   - **`LOCAL` / `BATCH` / `FULL`**: `b3 guard verify-run` (`{RUN_DIR}/evidence/<slug>.verify`, `--relevant-paths` or `--scope full` `ALL`; `--timeout-ms` default `600000`, `0` unbounded) or direct tool; run conflict-free `SHARED_READ_ONLY` checks concurrently with scoped auto-fix + `PREEXISTING_BASELINE` per `static-analysis.md`. Pass `.b3/config.toml` explicitly (`.,.b3/config.toml` for `FULL`) when `.b3/config.toml`-dependent across `verify-run`, `--reuse-from`, Finalize `verify-check`; omit otherwise for orchestration-only reuse.
3. **Map claims, controls & outcomes:** separate command success, explicit required-case execution (`--required-case` + structured results like `node-test-events`/`b3-test-results-v1`), and AC proof (reject empty selections, synthetic file passes, skipped/TODO targets, green siblings, wrong file/suite, ambiguous duplicates, incomplete/stale/mismatched reports; failing suite still fails; unrelated skip stays valid; unsupported runners need equivalent proof or stay unverified; plain receipts stay valid for lint/build/non-test probes; test names/pass counts/`compiles`/mock-only != assertion quality; perf needs matched baseline vs treatment):
   - fresh executed or validated `REUSE` evidence proves claim on current tree → `PASS`
   - executed evidence contradicts claim → `FAIL`
   - missing/unproven/untrusted/stale/incomplete/timed-out/wrong-env/`INCONCLUSIVE` → `UNKNOWN / INCOMPLETE`
4. **After a fix**, re-run the evidence that would have caught the issue (`verify-run` / `verify-check`). Skip immediate `verify-check` after exit-0 `verify-run` for the same cmd/scope/tree; revalidate on reuse, resume, changed inputs, or distinct acceptance boundary.
5. **Report compactly:** claim, revision (`HEAD` + `tree_hash`/receipt), strategy (`REUSE|LOCAL|BATCH|FULL`), command, exit code, scope/AC coverage, `pending_shared_checks`, log ref, and outcome. Never upgrade unmeasured claims to `PASS`.

## Progressive disclosure

- Live probes: [`references/runtime-verification.md`](references/runtime-verification.md); hard rules: `rules/verification.md`; review-loop: `review-loop/strategy.md`; static analysis: `workflows/references/static-analysis.md`
- Context routing (on demand): `workflows/references/context-routing.md` (multi-file discovery or `context-cache` reuse; skip known checks, never escalate into `/b3-ship`, commits, pushes, PR edits, or host config edits).

## Self-check & failure handling

Report what ran, what did not, commands, results, and outcome. Missing tools/network/wrong env/flaky/inconclusive → `UNKNOWN / INCOMPLETE` + blocker; never claim `PASS` without evidence.
