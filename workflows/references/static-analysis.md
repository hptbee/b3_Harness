# Adaptive Static Analysis, Verification & Offloading Contract (On-Demand)

Load **only when** analysis, verify, auto-fix, review, refactor, audit, or impl applies (skip in pure `/b3-plan`, `/b3-research`, `/b3-pr-{comment,reply}`). Heavy checks stay `WORKFLOW_ONLY` ([`hook-integration.md`](hook-integration.md)).

## 1. Adaptive Verification Decisions & Parent/Worker Split

Pick the cheapest safe check from risk, size (`XS..XXL`), consumers, closure, freshness, isolation, side effects, critical path, and `recommended_verify_scope` (run matching `review-inventory` or `diff-scope` before accepting verification receipts; require `diff-scope --prev-sha` for delta/unmatched inputs; never downgrade by size/risk alone):
- **`REUSE`:** Reuse fresh receipts (`b3 guard verify-run --reuse-from auto|<csv> [--scope <scope>]` or `verify-check --expected-scope <scope>`) across Preflight/task/review/Finalize when `command_sha256`, `env_hash`, scope (`full >= batch >= scoped`), closure (`ALL`, or `.,.b3/config.toml` when `.b3/config.toml`-dependent), sources, configs, and tree match (`auto` scans non-link `*.verify` in `evidence/`).
- **`LOCAL`:** Worker/inline runs scoped checks + safe auto-fix when collision-free (`recommended_verify_scope=scoped`, incl. ordinary docs past `800` lines, atomic commits).
- **`BATCH`:** Parent batches shared checks (ports, DBs, build/temp dirs, mutable fixtures) at integration boundaries w/o coupling commits or stalling critical paths (never narrow a batch receipt).
- **`FULL`:** Repo-wide (`--scope full`, `ALL`) on `recommended_verify_scope=full` (`CRITICAL`, manifest/config/`.b3/`, contract, `instruction_contract_change`, `>=L` code/tests, `>=3` modules — independently of `XS`/`S`+`LOW`), unproven closure, cross-boundary, or CI—never force full runs on localized proven changes.

- **Parent:** discovers native tools once; picks `REUSE|LOCAL|BATCH|FULL`; passes cmds/scope/constraints; runs `BATCH`/`FULL`; validates receipts.
- **Worker/inline:** runs assigned `LOCAL` checks + scoped auto-fix; returns receipts + `pending_shared_checks`; never rediscovers toolchain or claims done with pending checks.
- **Read-only:** `REUSE` valid receipts; run only missing checks; never mutate.

### Lifecycle verification tiers (L1-L5)

These are acceptance boundaries, not new native receipt scopes; retain REUSE/LOCAL/BATCH/FULL and required gates.

| Boundary | Minimum sufficient evidence |
| --- | --- |
| L1 Development | Exact affected regression/unit and meaningful negative; fast format/compile where applicable. |
| L2 Task completion | Affected integration suites, sibling behavior, changed contracts and unchanged consumers; scoped task receipt. |
| L3 Wave integration | Combined affected scope, cross-module/platform/dependency checks and independent integration review. |
| L4 Final candidate | Exact candidate: mandatory complete native verification, required platforms, packaging, MSRV and governance. |
| L5 Post-merge | Actual merged SHA/tree and required SHA-bound release verification; reuse only under supported exact-evidence contracts. |

A proven localized change may stay narrow through its applicable L1/L2 checks; don't demand FULL after every small edit. Native recommended full or unproved closure requires FULL before applicable acceptance; a scoped development check never certifies a FULL gate. Escalate uncertain impact, shared contracts, manifests/config, risk or cross-boundary behavior; narrow green is not closure.

Parent assigns one equivalent full execution per valid identity: same repo/revision/tree, effective test command/runner, inputs/config/deps, toolchain/environment, inventory, selectors and obligations. If required canonical preflight already executes equivalent complete coverage, use its actual full execution evidence and receipt instead of another identical full test; compare the underlying executed test and preserve additional preflight obligations. Discovery alone is not execution. Native REUSE still requires matching receipt command identity and freshness, not a status label. Preserve distinct platform, architecture, toolchain, environment or required-case obligations; when identity/coverage differs or evidence is missing, execute the missing gate. Native run-local ownership applies to equivalent `verify-run --reuse-from auto` requests; other identities remain independent. It is not a general scheduler or an exception to release acceptance.

Parent coordination: `VERIFY_RUNNING` (RC2) and run-check/resume `verification-coordination:RUNNING_OR_ABANDONED` indicate a reservation, not a PID-liveness oracle or completed proof. Wait only within the host's bounded observation window, inspect `run-check --resume-packet` and the actual owner's terminal result, and revalidate the exact receipt with `verify-check` (expected command, scope, paths, required cases and attempt where applicable). Classify confirmed live owner as RUNNING; otherwise unresolved reservation or absent/unproven result as INCOMPLETE; explicit canceled dispatch as CANCELED; native failed, timeout or input-mutated receipt as COMPLETED_FAILED; stale evidence as STALE; mismatched identity/contract as INCOMPATIBLE; only exact native VALID as COMPLETED_VALID. Reuse via the authorized native receipt path only after positive validation. A disappeared claim is not success or permission to blindly retry. Never remove an unknown/abandoned claim by PID or age; resolve missing/failed work through explicit coordinator recovery and authorization.

## 2. Project-Native Discovery & Adaptive Scope

1. Inspect configs read-only (never run unreviewed PR scripts); defaults: `cargo clippy`, `tsc --noEmit`, `ruff check`, `go vet`, `dotnet build`.
2. B3 guards: `mechanical-check`, `symbol-check`, `verify-check` (`src/guard/{mechanical,symbol,verify}.rs`).
3. Progressive fallback: `REUSE` tools → `FALLBACK` compiler + guards → `BOOTSTRAP` config **only** if authorized (+ `cargo audit`/`npm audit`, SAST/secrets if present).

- **Adaptive Scope:** `XS` files; `S` callers; `M` modules; `L` packages; `XL`/`XXL` repo-wide (CI stays enabled).
- **Coverage-gap:** run extra analyzers/`symbol-check` **only** on native gaps or refactors.

## 3. 4-Level Dead Code & Production-Consumer Verification

- `L1` local unused (compiler/linter); `L2` module orphans (`SYMBOL_ADVISORY` `orphan_internal`); `L3` exported API (`symbol-check`/workspace refs); `L4` dead flags/configs/deps (`cargo udeps`/`machete`, `knip`, `depcheck`; [`dependency-hygiene.md`](../../skills/engineering/refactoring/references/dependency-hygiene.md)).
- **Production-consumer verification:** `unit tests != runtime/production caller`—check runtime/config/wire/DB edges before flagging/deleting `L2`/`L3`. `SYMBOL_ADVISORY` non-blocking; `SYMBOL_FINDINGS` (`dangling_refs`) blocks (`exit 2`) unless FP.

- **Impact closure:** `SYMBOL_OK` is lexical, not dependency closure. Trace changed module/path + symbol identity through unchanged direct callers, re-exports and dynamic/config edges; reject unrelated namesakes. Mark each affected behavior `VERIFIED` (test/receipt), `UNAFFECTED_WITH_REASON`, or `UNRESOLVED`. Narrow green alone is not closure; widen to `FULL` if unproved. Localized `LOW` with proven closure stays narrow.

## 4. Duplicates, Complexity, Security & Boundaries

- Offload AST/token dupes, complexity, SAST/secrets, boundaries to repo tools + `mechanical-check`; separate `CONFIRMED REDUNDANCY` from `INTENTIONAL COMPLEXITY` ([`residue-checklist.md`](../../skills/engineering/code-review/references/residue-checklist.md)), never LOC alone.

## 5. Scoped Safe Auto-Fix & Receipt Closure

- **Mode safety:** `Inline / Sequential` → `allowed-paths`; `Shared Disjoint Writes` → `check-wave --partition` + ownership; `Isolated Writes` → `check-worktree` + ownership; `Read-only` → no auto-fix.
- **Scoped mutation:** verify path targeting; run repo-wide mutators **only when** task owns the entire affected scope (deterministic fixes only; never suppressions w/o rationale or rewrites).
- **Receipt closure:** `src/guard/verify.rs` is **supplementary protection** (pre/post hashes catch net drift, not ABA; `--timeout-ms` default `600000`, `0` unbounded). List inputs in `--relevant-paths` or omit (`ALL`); edits cause `VERIFY_STALE` → run before final `verify-run`. Implicit `ALL` and unrelated scopes strip gitignored `.b3/config.toml` orchestration-only sections (`models*`, `planning*`, `parallel*`, `context*`, `hooks*`) so unrelated checks preserve orchestration-only reuse; any check depending on `.b3/config.toml` **must** pass `.b3/config.toml` explicitly (`--relevant-paths <paths>,.b3/config.toml` scoped; `--scope full --relevant-paths .,.b3/config.toml` full) across `verify-run`, `--reuse-from`, and Finalize `verify-check`.

## 6. Narrow Baseline & Mechanical Review Offloading

- **Exit-0 regressions:** Compare individual diagnostics (finding fingerprints), not totals, incl. consumers. Ignore **only** unrelated, unchanged, non-blocking `PREEXISTING_BASELINE` findings.
- **Pre-review & Review Loop:** offload deterministic checks (`verify-run`/`verify-check --reuse-from/--expected-scope`, `mechanical-check`, lint, `symbol-check` on refactors) before AI review; pass compact digest. `review-loop/strategy.md` Iter 1 reuses fresh Parent guards & lint on same tree/`HEAD`/scope; post-fix `verify-run` covers `delta_files`+configs w/o dupe lint. Keep `b3 hook` Tier 0 (`p95 < 10 ms`) & Tier 1 lint-free.

## 7. Guardrail Promotion

Promote recurring defects: `types/structure -> lint/CI with prove-it-bites -> skill prose`; shrink-only allowlists for existing debt (no numeric ratchets).
