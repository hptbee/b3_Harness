# Adaptive Static Analysis, Verification & Offloading Contract (On-Demand)

Load **only when** analysis, verify, auto-fix, review, refactor, audit, or impl applies (skip in pure `/b3-plan`, `/b3-research`, `/b3-pr-{comment,reply}`). Heavy checks stay `WORKFLOW_ONLY` ([`hook-integration.md`](hook-integration.md)).

## 1. Adaptive Verification Decisions & Parent/Worker Split

Pick the cheapest safe check from risk, size (`XS..XXL`), consumers, closure, freshness, isolation, side effects, critical path, and `diff-scope` `recommended_verify_scope` (never size alone):
- **`REUSE`:** Reuse fresh receipts (`b3 guard verify-run --reuse-from auto|<csv> [--scope <scope>]` or `verify-check --expected-scope <scope>`) across Preflight/task/review/Finalize when `command_sha256`, `env_hash`, scope (`full >= batch >= scoped`), closure (`ALL` for `full`), sources, configs, and tree match (`auto` scans non-link `*.verify` in `evidence/`).
- **`LOCAL`:** Worker/inline runs scoped checks + safe auto-fix when collision-free (`recommended_verify_scope=scoped`, atomic commits).
- **`BATCH`:** Parent batches shared-resource checks (ports, DBs, build/temp dirs, mutable fixtures) at integration boundaries w/o coupling commits or stalling critical paths (never narrow a batch receipt).
- **`FULL`:** Repo-wide (`--scope full`, `ALL`) on `recommended_verify_scope=full` (`CRITICAL`, manifest/config, contract, `>=L`, `>=3` modules), unproven closure, cross-boundary impact, or CI—never force full runs on localized changes with proven closure.

- **Parent:** discovers native tools once in Preflight/dispatch; picks `REUSE|LOCAL|BATCH|FULL`; passes cmds/scope/constraints; runs `BATCH`/`FULL`; validates receipts.
- **Code-writing Worker (or inline):** runs assigned `LOCAL` checks + scoped auto-fix; returns receipts + `pending_shared_checks`; never rediscovers toolchain or claims done with pending checks.
- **Read-only Worker:** `REUSE` valid receipts; run only missing read-only checks; never mutate or auto-fix.

## 2. Project-Native Discovery & Adaptive Scope (Parent-Once, Untrusted-Safe)

1. **Repo scripts & configs:** inspect read-only first; never run unreviewed PR scripts/plugins.
2. **Toolchain defaults:** `cargo clippy`, `tsc --noEmit`, `ruff check`, `go vet`, `dotnet build`.
3. **B3 deterministic guards:** `mechanical-check`, `symbol-check`, `verify-check` (`src/guard/{mechanical,symbol,verify}.rs`).
4. **Progressive fallback:** `REUSE` repo tools → `FALLBACK` compiler/typecheck + `mechanical-check` + `symbol-check` (0 config churn) → `BOOTSTRAP` config **only** if authorized.
5. **Security & boundary analyzers:** `cargo audit`/`npm audit`, SAST/secrets, circular/layer checks when present.

- **Adaptive Scope (size × risk/dependency impact):** `XS`: changed files; `S`: changed symbols/consumers; `M`: affected modules; `L`: affected packages; `XL`: repo-wide if needed; `XXL`: repo-wide + arch (CI stays enabled).
- **Coverage-gap rule:** invoke specialized analyzers and `symbol-check` **only** on native coverage gaps or refactors—never duplicate clean native checks.

## 3. 4-Level Dead Code & Production-Consumer Verification

| Level | Scope | Typical Signal / Tool |
| --- | --- | --- |
| `L1` | Local / private unused | Unused locals/params/helpers/imports (compiler/linter) |
| `L2` | Module-internal unreferenced | Module/package orphans (`SYMBOL_ADVISORY` `orphan_internal`, internal lints) |
| `L3` | Exported / public API unreferenced | Workspace unreferenced exports (`symbol-check`, workspace refs) |
| `L4` | Unreachable / dead config / unused deps | Dead branches/flags/configs, unused deps (`cargo udeps`/`machete`, `knip`, `depcheck`; [`dependency-hygiene.md`](../../skills/engineering/refactoring/references/dependency-hygiene.md)) |

- **Production-consumer verification (before deletion/blocking):** `unit tests != runtime/production caller`. Check runtime entrypoints and beyond-grep edges (dynamic imports, config, wire/DB schemas) separately from tests before flagging/deleting `L2`/`L3`. `SYMBOL_ADVISORY` non-blocking; `SYMBOL_FINDINGS` (`dangling_refs`) blocks (`exit 2`) unless textual FP.

## 4. Duplicates, Complexity, Security & Boundaries

- Offload AST/token duplicates, complexity, SAST/secrets, and boundary checks to repo tools + `mechanical-check` first; distinguish `CONFIRMED REDUNDANCY` from `INTENTIONAL COMPLEXITY` ([`residue-checklist.md`](../../skills/engineering/code-review/references/residue-checklist.md)), never LOC alone.

## 5. Scoped Safe Auto-Fix & Receipt Closure

- **Mode safety:** `Inline / Sequential` → `allowed-paths`; `Shared Disjoint Writes` → `check-wave --partition` + ownership; `Isolated Writes` → `check-worktree` + ownership; `Read-only` (`/b3-{audit,review}`) → no auto-fix.
- **Scoped mutation:** verify path targeting before shared-WT runs. Isolation never replaces `allowed-paths`; run repo-wide mutators **only** when the task owns the entire affected scope (else targeted fixes/Parent cleanup).
- Deterministic fixes only (fmt, unused imports, safe `--fix`); **never** add suppressions without rationale or behavioral rewrites.
- **Receipt closure:** `src/guard/verify.rs` matchers are **supplementary protection** only (pre/post hashes detect net drift, not ABA; `--timeout-ms` default `600000`, `0` unbounded). List inputs in `--relevant-paths` or omit (`ALL`). Edits cause `VERIFY_STALE` → run before final `verify-run`.

## 6. Narrow Baseline & Mechanical Review Offloading

- **Exit-0 regressions:** `exit 0` ≠ zero regressions. Compare individual diagnostics (finding fingerprints), not totals, incl. impacted consumers. Ignore **only** unrelated, unchanged, non-blocking `PREEXISTING_BASELINE` findings; act on security/correctness/CI/AC impacts.
- **Pre-review & Review Loop:** offload deterministic checks (`verify-run`/`verify-check` w/ `--reuse-from`/`--expected-scope`, `mechanical-check`, lint, `symbol-check` on refactors/gaps) before AI review; pass compact digest (`tool: pass/fail + regressions + PREEXISTING_BASELINE`). `review-loop/strategy.md` Iter 1 reuses fresh Parent guards + lint on same tree/`HEAD`/scope; post-fix `verify-run` covers `delta_files`+configs without dupe lint. Keep `b3 hook` Tier 0 (`p95 < 10 ms`) & Tier 1 free of heavy linters.

## 7. Guardrail Promotion

Promote recurring defects down the stack: `types/structure -> lint/CI with prove-it-bites -> skill prose`. Use shrink-only allowlists for existing debt (no numeric ratchet baselines).
