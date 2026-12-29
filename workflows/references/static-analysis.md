# Static Analysis/Verification

Load **only when** analysis/verify/auto-fix/review/refactor/audit/impl; skip pure plan/research/PR reply/comment. Heavy→`WORKFLOW_ONLY` ([hooks](hook-integration.md)).

## 1. Verify

Cheapest safe: risk/XS..XXL, consumers/closure/freshness/isolation/side effects/critical path & `recommended_verify_scope`: matching `review-inventory` or `diff-scope` before accepting; `diff-scope --prev-sha` delta/unmatched. No size/risk-only downgrade.
- **REUSE:** `verify-run --reuse-from auto|<csv>` or `verify-check --expected-scope <scope>` preflight/task/review/Finalize: matching command_sha256/env_hash, scope (full>=batch>=scoped), closure, sources/config/tree. Auto: non-link sibling `evidence/*.verify`. Explicit `--test-results-format`: compatible native parser proof or fresh execution/parse; explicit `--test-results-file`: fresh execution/artifact, validated path/lock, no reconstruction.
- **LOCAL:** worker/inline scoped check/safe auto-fix on proven closure (`recommended_verify_scope=scoped`, incl. ordinary docs >800 lines), atomic commits.
- **BATCH:** Parent shared ports/DB/build/temp/fixtures at integration; no commit/critical-path coupling/narrow batch.
- **FULL:** `--scope full`, `ALL` on `recommended_verify_scope=full` (CRITICAL, manifest/config/`.b3/`, contract, `instruction_contract_change`, >=L code/tests, >=3 modules regardless XS/S+LOW), unproven closure, cross-boundary or CI; proven local stays narrow.
- Parent discovers once; sets strategy/cmd/scope/constraints, runs BATCH/FULL, validates receipts. Worker LOCAL receipt+`pending_shared_checks`, no rediscovery/false done. Read-only reuse/missing checks, no mutation.

### Lifecycle verification tiers (L1-L5)

Acceptance tiers, not new native receipt scopes.
| Boundary | Evidence |
| --- | --- |
| L1 Development | Affected unit/regression+meaningful negative; fmt/compile as needed. |
| L2 Task completion | Affected integration/siblings/contracts/unchanged consumers; receipt scoped. |
| L3 Wave integration | Combined scope/cross-module/platform/deps, independent review. |
| L4 Final candidate | Exact complete native+required platforms/packaging/MSRV/governance. |
| L5 Post-merge | Actual merged SHA/tree+required SHA-bound release proof. |

Proven local L1/L2 narrow; native full or unproved closure requires FULL before acceptance. Scoped never certifies a FULL gate.
Parent: one equivalent full execution per repo/revision/tree/command/runner/inputs/config/deps/toolchain/env/inventory/selectors/obligations. Canonical preflight: actual full execution evidence and receipt; discovery/status≠proof; keep extras. Preserve distinct platform, architecture, toolchain, environment or required-case obligations; run missing/incompatible gate. Run-local only equivalent `verify-run --reuse-from auto`, not scheduler/release exception.

### Ownership/resume

`VERIFY_RUNNING` RC2 or `verification-coordination:RUNNING_OR_ABANDONED` ≠ liveness/proof. Parent bounded host wait: `run-check --resume-packet`, actual owner terminal result, `verify-check` exact cmd/scope/paths/cases/attempt. Confirmed live RUNNING; unresolved/absent/unproven INCOMPLETE; canceled CANCELED; failed/timeout/input-mutated COMPLETED_FAILED; stale STALE; mismatch INCOMPATIBLE; only exact VALID COMPLETED_VALID. Reuse authorized native receipt only. Disappeared claim ≠ retry permission; no PID/age reclaim; authorized coordinator recovery.

External parser failure: [diagnostic only](../../scripts/README.md#cargo-log-comparison-diagnostic-only); keep original FAIL/actual child RC/raw logs. Not native proof; no valid receipt→rerun minimum required gate.

## 2. Tools

1. Read configs; no unreviewed PR scripts: cargo clippy, tsc --noEmit, ruff check, go vet, dotnet build.
2. Guards: mechanical-check/symbol-check/verify-check.
3. REUSE tools→FALLBACK compiler/guards→BOOTSTRAP config if authorized (+audit/SAST/secrets if present).
- **Adaptive Scope:** XS files/S callers/M modules/L packages/XL/XXL repo-wide; CI stays enabled.
- **Coverage-gap:** extra analyzers/`symbol-check` only on native gaps/refactors.

## 3. Dead code

- L1 local unused (compiler/linter); L2 orphan modules (SYMBOL_ADVISORY orphan_internal); L3 exported API (symbol/workspace refs); L4 flags/config/deps (udeps/machete/knip/depcheck; [dependency-hygiene](../../skills/engineering/refactoring/references/dependency-hygiene.md)).
- **Production-consumer verification:** unit tests != runtime/production caller; check runtime/config/wire/DB before L2/L3 flag/delete. SYMBOL_ADVISORY nonblocking; SYMBOL_FINDINGS dangling_refs RC2 blocks unless FP.
- **Impact closure:** SYMBOL_OK lexical. Trace module/path+symbol, unchanged callers/re-exports/dynamic-config; reject namesakes. Affected behavior VERIFIED (test/receipt)/UNAFFECTED_WITH_REASON/UNRESOLVED. Unproved -> FULL, localized LOW proven stays narrow.

## 4. Offload

Repo tools+mechanical-check: AST/token dupes/complexity/SAST/secrets/boundaries; CONFIRMED REDUNDANCY vs INTENTIONAL COMPLEXITY, not LOC ([checklist](../../skills/engineering/code-review/references/residue-checklist.md)).

## 5. Fix

- Inline / Sequential: allowed-paths; Shared Disjoint Writes: check-wave --partition+ownership; Isolated Writes: check-worktree+ownership; Read-only: no auto-fix.
- Verify paths; repo-wide mutator only when task owns the entire affected scope; deterministic fixes, no rewrites; justify suppressions.
- `verify.rs` supplementary protection (pre/post hashes net drift, not ABA; --timeout-ms default600000, 0 unbounded). Inputs `--relevant-paths` (omit=ALL); edits VERIFY_STALE -> final verify-run after checks. Implicit ALL/unrelated scopes strip gitignored `.b3/config.toml` orchestration-only models*/planning*/parallel*/context*/hooks*; preserves orchestration-only reuse. Config-dependent scoped `--relevant-paths <paths>,.b3/config.toml`; full `--scope full --relevant-paths .,.b3/config.toml` for verify-run/reuse/final verify-check.

## 6. Baseline

- Exit0: Compare individual diagnostics (fingerprints), not totals; incl. consumers. Ignore only unrelated, unchanged, non-blocking PREEXISTING_BASELINE.
- Pre-review verify-run/check/mechanical/lint/refactor symbol; digest. Iter1 reuse fresh Parent guards/lint same tree/HEAD/scope; post-fix delta_files+configs, no dupe lint. Hook Tier0 p95<10ms, Tier1 lint-free.

## 7. Promote

Recurring defects: types/structure→lint/CI prove-it-bites→skill prose; shrink-only debt allowlists, no numeric ratchets.
