# Test Quality, Sensitivity & Advanced Testing (On-Demand)

## 1. Strong Tests (4 Required Properties)

Every meaningful test establishes:
1. **Protected behavior:** names the behavior/risk (`rejects empty email`, `preserves peer receipt`).
2. **Independent expected results:** derived from domain literals/specs — never by calling or copying production helpers.
3. **Observable outcomes:** asserts returned values, persisted state, wire responses, exit codes, or accessible UI state via real APIs/types.
4. **Specific detectable failure:** failure output pinpoints what broke, and the test would fail if the intended defect returned.

## 2. Anti-Patterns to Prevent

- Tests mirroring production calculations or asserting implementation-derived values.
- Mock-echo / call-count-only tests bypassing the real behavior (unless the outbound call *is* the contract).
- Render-only UI tests without state/behavior/a11y assertions.
- Snapshot updates without behavioral justification.
- Tests passing regardless of whether the fix exists (wrong branch/vacuous assertion).
- Excessive coupling to private implementation details or test-only prod hooks (`resetForTest()`, `destroy()`).
- Coverage padding or weakened assertions introduced to turn a test green.
- Arbitrary `sleep` delays as concurrency proof (prefer deterministic barriers/latches).
- Blind deletion of skipped/ignored tests without unskipping/running or proving removal.

## 3. Sensitivity Verification (Critical Decision Logic)

Verify tests actually fail for the **intended** reason using safe, isolated techniques:
- Known-bad baseline (`RED -> GREEN` on bugfixes or new regressions) and preserved positive controls.
- Negative control (invalid input/denied role/unmatched condition must fail).
- Targeted condition inversion or boundary-value substitution (`<` vs `<=`, `n-1 / n / n+1`).
- Small isolated mutation spot-check in a disposable copy/worktree (never leave temporary mutations in the delivered candidate).

## 4. Targeted Mutation & Property-Based Testing (Opt-In, Bounded)

Use existing project tooling when available — **never** add mandatory dependencies or full mutation campaigns into normal `/b3-ship` runs. When optional tooling is absent, note it honestly (`UNKNOWN / INCOMPLETE` only if explicitly required) and use lightweight manual inversion/generator checks.

- **Targeted mutation testing** (e.g., Rust `cargo-mutants` scoped via `--in-diff`/`-f`/`--re`/`--exclude-re` on a disposable copy, never unguarded `--in-place` on the live tree; or ecosystem equivalent): consider for critical branching, validators, permission/ownership checks, state-transition guards, high-risk fixes, and historically recurring defects. Bound runtime/resources and classify equivalent mutants instead of treating every survivor as a defect.
- **Property-based / state-machine testing** (e.g., Rust `proptest` or deterministic seeded generators): consider for parsers, normalization, transformations, boundary combinations, state machines, idempotency, ownership isolation, round-trips, and invariants over generated operation sequences. Record seeds or minimized regression cases for deterministic replay.
