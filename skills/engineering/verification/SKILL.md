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
2. **Strategy (`REUSE` | `LOCAL` | `BATCH` | `FULL`)** per `workflows/references/static-analysis.md` (L1-L5 lifecycle tiers; matching `review-inventory` or `b3 guard diff-scope` before accepting; `--prev-sha` on deltas; `FULL` on `recommended_verify_scope=full`—instructions, contracts, `.b3/`, CI, even `XS`/`S`+`LOW`—unproven closure, cross-boundary, `CRITICAL`, manifests/configs):
   - **`REUSE`**: `--reuse-from <csv> [--scope full|scoped]` on `verify-run` or `verify-check --expected-cmd ... --expected-scope ... --relevant-paths <csv|ALL>` (`VERIFY_STALE`/`MISMATCH`/`SCOPE_MISMATCH`/`CORRUPT` fail closed).
   - **`LOCAL` / `BATCH` / `FULL`**: `b3 guard verify-run` (`{RUN_DIR}/evidence/<slug>.verify`, `--relevant-paths` or `--scope full` `ALL`; `--timeout-ms` default `600000`, `0` unbounded) or direct tool; run conflict-free `SHARED_READ_ONLY` checks concurrently with scoped auto-fix + `PREEXISTING_BASELINE`. Pass `.b3/config.toml` explicitly (`.,.b3/config.toml` for `FULL`) when config-dependent; omit otherwise.
3. **Map claims, controls & outcomes:** separate exit-0, required-case proof (`--required-case 'file=<p>|suite=<s>|case=<c>'` + `--test-results-format node-test-events|b3-test-results-v1` + `--test-results-file <p>` or `B3_VERIFY_RESULTS_PATH`; `b3-test-results-v1`: `{"schema":"b3-test-results-v1","cases":[{"file","suite","case","status":"pass|fail|skip|todo"}]}`), and AC proof (reject empty/synthetic file passes/skipped/TODO/wrong-file/duplicate/stale reports; failing suite fails; unrelated skip stays valid; plain receipts stay valid for non-test probes; perf needs matched baseline vs treatment):
   - fresh executed or validated `REUSE` evidence proves claim on current tree → `PASS`
   - executed evidence contradicts claim → `FAIL`
   - missing/unproven/untrusted/stale/incomplete/timed-out/wrong-env/`INCONCLUSIVE` → `UNKNOWN / INCOMPLETE`
4. **After a fix**, re-run the evidence that would have caught the issue (`verify-run`/`verify-check`). Map applicable original/preservation/sibling case identities, outcomes and candidate evidence per finding (see `review-quality.md` section 6); include required cases in proof/receipt where supported. Missing required witness: `FIXED`/`UNVERIFIED`, not `VERIFIED`. Skip immediate `verify-check` after exit-0 `verify-run` on identical cmd/scope/tree; revalidate on reuse, resume, edits, or new acceptance boundary.
5. **Report compactly:** claim, revision (`HEAD` + `tree_hash`/receipt), strategy, cmd, exit code, scope/AC coverage, `pending_shared_checks`, log ref, outcome. Never upgrade unmeasured claims to `PASS`.

## Progressive disclosure

- Live probes: [`references/runtime-verification.md`](references/runtime-verification.md); rules: `rules/verification.md`; loop: `review-loop/strategy.md`; static: `workflows/references/static-analysis.md`; routing (on demand): `workflows/references/context-routing.md` (no Ship/commit/push/PR/host edits).

## Self-check & failure handling

Report what ran, what did not, cmds, results, outcome. Missing tools/network/wrong env/flaky/inconclusive → `UNKNOWN / INCOMPLETE` + blocker; never claim `PASS` without evidence.
