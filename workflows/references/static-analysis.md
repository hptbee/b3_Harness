# Adaptive Static Analysis, Verification & Offloading Contract (On-Demand)

Conditional contract (`0 B` always-on; load **only when** code analysis, verify, auto-fix, review, refactor, audit, or impl applies — skip in pure `/b3-plan`, `/b3-research`, `/b3-pr-{comment,reply}`). Heavy checks stay `WORKFLOW_ONLY` ([`hook-integration.md`](hook-integration.md)).

## 1. Adaptive Verification Decisions & Parent/Worker Split

Pick the least expensive safe decision per check from risk (`LOW|MEDIUM|HIGH|CRITICAL`), size (`XS..XXL`), changed files/consumers, dependency/config closure, receipt freshness, worker isolation, shared side effects, and critical-path impact (never size alone):
- **`REUSE`:** Reuse fresh compatible receipts (`b3 guard verify-check` / `verify-run --reuse-from <csv> --expected-scope <scope>`) only when exact command (`command_sha256`), execution env (`env_hash`), scope (`full >= batch >= scoped`), path closure (`ALL` for `full`/repo-wide), sources, configs/manifests, and repo state match (never command string alone).
- **`LOCAL`:** Worker/inline runs scoped checks + authorized safe auto-fix when collision-free (preferred when tasks need independent atomic commits).
- **`BATCH`:** Parent consolidates compatible expensive/shared-resource checks at integration boundaries (quiescent wave/combined commit) when inputs are stable and batching lowers cost without coupling independent commits or delaying critical-path unlocks (no artificial wave barriers; never narrow a batch receipt).
- **`FULL`:** Repo-wide verification (`--scope full`, omits `--relevant-paths` / natively requires `ALL`) only when justified by unproven closure, cross-boundary impact, `CRITICAL` risk, or mandatory CI/repo policy—keep mandatory gates, never force repo-wide lint/test on localized `HIGH` changes with proven closure.

- **Parent:** discovers native tools once in Preflight/dispatch; selects `REUSE|LOCAL|BATCH|FULL`; passes only assigned cmds/scope/constraints; coordinates `BATCH`/`FULL`; validates receipts before acceptance.
- **Code-writing Worker (or inline):** runs assigned `LOCAL` checks + scoped auto-fix; returns compact receipts + explicit `pending_shared_checks`; never rediscovers the toolchain or claims verified completion with pending required checks.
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
| `L4` | Unreachable / dead config / unused deps | Dead branches/flags/configs, unused deps (`cargo udeps`/`machete`, `knip`, `depcheck`) |

- **Production-consumer verification (before deletion/blocking):** `unit tests != runtime/production caller`. Grep runtime entrypoints separately from tests before flagging/deleting `L2`/`L3` symbols. `SYMBOL_ADVISORY` non-blocking; `SYMBOL_FINDINGS` (`dangling_refs`) blocks (`exit 2`) unless proven textual FP.

## 4. Duplicates, Complexity, Security & Boundaries

- Offload AST/token duplicates, complexity, SAST/secrets, and boundary checks to repo tools + `mechanical-check` first; distinguish `CONFIRMED REDUNDANCY` from `INTENTIONAL COMPLEXITY` ([`residue-checklist.md`](../../skills/engineering/code-review/references/residue-checklist.md)), never LOC alone.

## 5. Scoped Safe Auto-Fix & Receipt Closure

- **Mode safety:** `Inline / Sequential` → `allowed-paths`; `Shared Disjoint Writes` → `check-wave --partition` + ownership; `Isolated Writes` → `check-worktree` + ownership; `Read-only` (`/b3-{audit,review}`) → no auto-fix.
- **Scoped mutation:** verify path targeting before shared-WT runs. Isolation never replaces `allowed-paths`; run repo-wide mutators **only** when the task owns the entire affected scope (else targeted fixes/Parent cleanup).
- Deterministic fixes only (fmt, unused imports, safe `--fix`); **never** add suppressions without rationale or behavioral rewrites.
- **Receipt closure:** `src/guard/verify.rs` matchers are **supplementary protection** only, not proof of closure. List all inputs in `--relevant-paths`, or omit (`ALL`) if unproven. Edits cause `VERIFY_STALE` → run before final `verify-run`.

## 6. Narrow Baseline & Mechanical Review Offloading

- **Exit-0 regressions:** `exit 0` ≠ zero regressions. Compare individual diagnostics (finding fingerprints), not totals, incl. impacted consumers. Ignore **only** unrelated, unchanged, non-blocking `PREEXISTING_BASELINE` findings; act on security/correctness/CI/AC impacts.
- **Pre-review & Review Loop:** offload deterministic checks (`verify-run`/`verify-check` w/ `--reuse-from`/`--expected-scope`, `mechanical-check`, lint, `symbol-check` on refactors/gaps) before AI review; pass compact digest (`tool: pass/fail + regressions + PREEXISTING_BASELINE`). `review-loop/strategy.md` Iter 1 reuses fresh Parent guards + lint on same tree/`HEAD`/scope; post-fix `verify-run` covers `delta_files`+configs without dupe lint. Keep `b3 hook` Tier 0 (`p95 < 10 ms`) & Tier 1 free of heavy linters.
