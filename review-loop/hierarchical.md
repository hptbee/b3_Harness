# Hierarchical Review (`L` / `XL` / `XXL`)

Load the hierarchical procedure **only** when `size_class` is `L`, `XL`, or `XXL` (never on `always-on` or `XS`/`S`/`M` runs); the capacity-planning section is a standalone on-demand reference for ledger-required scopes of any size. Reuses `b3-*` roles, `b3 guard`, and `strategy.md`'s conditional `context-routing.md` rules (pass 1L `context_hint:` per unit, default `context_hint: tools=native cache=none`; never paste).

## Resolved Config, Defaults & Safety Ceilings

- **Resolved config (authoritative):** Consume `size_class`, units, and limits emitted by `b3 guard review-inventory` / `b3 guard review-ledger` (`src/config.rs` / `config.toml` `[review]`, `[review.sizing]`, `[parallel]`; [`../docs/configuration.md`](../docs/configuration.md)) rather than recomputing thresholds manually.
- **Non-overridable safety ceilings:** `PARTITION_INCOMPLETE` (`exit 2`) fails closed; `passes_used` advances monotonically and `max_passes` cannot increase after initialization (see [charge contract](spec.md#ledger-charge-accounting)); `CRITICAL` allows zero waivers (free-form or `WAIVER:...` -> `LEDGER_BLOCKED`); `SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL`.

| Tier | Partitioning | Iter caps | Concurrency | Budget (`max_passes`) |
| --- | --- | --- | --- | --- |
| `L` | Cohesive units (`<= 4` coalesced) | L2 `3`/unit, L3 `2` | Adaptive (`dispatch-naming.md`) | [Resolved cap](../docs/configuration.md#21-advisory-preferences-configtoml); recommend split if multi-feature |
| `XL` | Cohesive units (`<= 4` coalesced) | L2 `3`/unit, L3 `2` | Adaptive (`dispatch-naming.md`) | Resolved cap; deeper contract + cross-unit review |
| `XXL` | **Dynamic** cohesive units (oversized buckets subdivided by dir/contracts/feature/imports) | L2 `3`/unit, L3 `2` | Adaptive (`parallel.max_concurrency` `1..64`) | Resolved scaled cap; stop `INCOMPLETE` if exhausted with work outstanding, never skip units |

## Manual capacity planning

On demand before a flow that already requires a ledger, consult `b3 guard review-inventory` for units, size, risk and `final_review_required`/triggers, `b3 config get --key review.max_iterations` for the resolved standard preference, and the [cap rules](../docs/configuration.md#21-advisory-preferences-configtoml) for the effective initial cap (or authorized explicit cap). For resume, read the actual ledger and check live evidence; use actual spent capacity, not a default cap. Apply the [minimum-charge contract](spec.md#ledger-charge-accounting), including effective dynamic triggers and other known charges.

- Fresh example: S/LOW instruction-contract work (#124) had 5 units, no cross-unit charge and required final review: minimum 6 against default cap 5. Cap 6 leaves zero remediation headroom; cap 7 chosen before init leaves one charge, not necessarily a full review/fix round.
- Resume example: cap 7, spent 5, one stale unit and outstanding mandatory final review (all other evidence current, no other charges). Remaining capacity `7 - 5 = 2`; minimum remaining `1 + 1 = 2`; planning slack `0`. Re-review those obligations without resetting spent capacity.
- Planning descriptions (not native statuses): `INSUFFICIENT` (negative slack), `NO_REMEDIATION_HEADROOM` (zero; warn), `FEASIBLE_MINIMUM` (positive, not a convergence guarantee), `UNKNOWN` (unresolved inputs). No new runtime gate or mandatory load; optional ledger-free LOW paths stay optional. Before init, escalate insufficient capacity for an owner-authorized bounded initial cap or genuinely independent split. On resume, preserve fail-closed gates and escalate if mandatory work cannot fit. Never auto-raise, reset/recreate to erase spend, artificially split, waive coverage/independence, or invent evidence.

## Five Hierarchical Levels (`XXL` & Multi-Unit `L`/`XL`)

### Level 0 — Deterministic Inventory (`0 LLM tokens`)
Run `b3 guard review-inventory` (`--base-sha`, optional `--target-ref`, `--max-concurrency`); once L0 runs `review-inventory`, do not re-run full `diff-scope`:
- **Level 0:** Emits T-shirt `size_class`, files/LOC, `change_types`, `contract_files`, `generated_files`, `test_files`, `noise_files`, decoupled PR & per-unit `risk_level` / `risk_signals` / `recommended_specialists`, `recommended_perspectives`, `required_behavioral_dims`, `final_review_required`, `final_review_triggers`, Level-1 dispatch (`l1_specialists`, `l1_skip_rationale`), `split_recommended`, and cohesive `unit|U01|...` slices (paired tests preserved).
- Initialize resumable tamper-evident coverage ledger (manual capacity planning above is advisory):
  `b3 guard review-ledger --action init --ledger-path "{RUN_DIR}/review-loop/<slug>/ledger.md" [--max-concurrency N] [--max-passes M] [--review-independence UNKNOWN|INDEPENDENT|SINGLE_AGENT_LIMIT]`
  (Defaults to `UNKNOWN`; fails closed before creating objects on sensitive untracked files, dirty submodules, or unsafe partitions.)
- If `split_recommended=true` and units are independently mergeable, advise splitting into stacked/feature PRs; if reviewed here, execute Levels 1–4 across **all** units.

### Level 1 — Conditional Architecture & Shared Contract Review
Dispatch Level 1 **only when `l1_specialists != none`** (`contract_files` non-empty or PR `risk_signals` justify `b3-architecture-reviewer`, `b3-security-reviewer`, or `b3-performance-reviewer`):
- When `l1_specialists=none` (e.g., verified `LOW`-risk docs-only or isolated changes with zero contract/arch signals), **skip Level 1** and record `l1_skip_rationale` (`low-risk-docs-only` / `low-risk-isolated-no-contracts` / `no-contract-or-arch-signals`).
- When dispatched, run `SHARED_READ_ONLY` `l1_specialists` concurrently over `contract_files`, schema/migration boundaries, data/state flow, transaction/concurrency invariants, and dependency blast radius only (never full unit bodies), and record contract invariants for Level 2 briefs.

### Level 2 — Adaptive Concurrent Unit Review
Process active `PENDING`/`IN_PROGRESS`/`STALE` units concurrently per `dispatch-naming.md` (scaling via `--max-concurrency` without fixed `4` caps):
1. **Isolated context packet:** pass ONLY unit `files_csv` + relevant `contract_files` + Level 1 invariants (if any) + 1L `context_hint:` + unit `risk`/`specialists` + active findings + applicable existing ACs, `recommended_perspectives` and assigned `required_behavioral_dims` with a coverage owner (`<= 25L` Reviewer, `<= 20L` Fixer caps; never broadcast full PR or duplicate shared invariants). Optionally record immutable unit anchors via `b3 guard context-cache`: bind `contract_files` (`read_only_deps`) via `--anchor-paths` and Level 1 invariants via SHA-256 `--summary-ref` (verified under `{RUN_DIR}/`).
2. **Risk-based specialist dispatch per unit (concurrent `SHARED_READ_ONLY` when triggered):**
   - `LOW`: 1 fresh `b3-reviewer` only (skip specialists; record `rationale=low-risk-doc-or-local`).
   - `MEDIUM`: fresh `b3-reviewer`; add triggered specialist if justified (or explicit non-empty/non-`none`/non-`WAIVER:` skip rationale).
   - `HIGH`: fresh `b3-reviewer` + `recommended_specialists` (or explicit non-waiver skip rationale) + scoped `verify-run` receipt covering `files_csv` on code units.
   - `CRITICAL`: fresh `b3-reviewer` + mandatory `recommended_specialists` + scoped `verify-run` receipt on code units (no waivers per safety ceilings above).
3. **Bounded unit loop:** `Review -> Fix -> Verify (b3 guard verify-run --reuse-from) -> fresh Re-review` (within the L2 iter cap, `b3 guard diff-scope --prev-sha` deltas Iter 2+; reuse valid unit `context-cache`, invalidate on anchor/contract/summary/graph-SHA drift; non-overlapping unit fixes may run concurrently via `check-wave --partition` + targeted `LOCAL`/`BATCH` re-verification; reuse `fixer_agent` per unit until Tier-1 breaker).
4. **Update ledger after each unit (single-writer):** Return assigned-dimension evidence to Parent; `b3 guard review-ledger --action update --ledger-path ... --unit-id U0N --status REVIEWED|BLOCKED|INCOMPLETE --specialists ... --findings ... --receipt-path ...`. For optional Bugbot (`review.bugbot != off`), parent owns **1 full-PR** pre-dispatch (`--bugbot-status dispatched --bugbot-scope ...`) and completion (`--bugbot-status completed --bugbot-dispatch-id <id>`) per compatible snapshot — never 1 per L2 unit (`partial_unit` never certifies `required`; see [`convergence.md`](convergence.md) §5).
   - Never rely solely on file-extension exemptions for **generated code** (`*.generated.*`, `*.pb.*`, `*.Designer.cs`, `*.g.cs`): inspect generator inputs/provenance and record verification/rationale in unit notes.

### Level 3 — Cross-Unit Integration & Final Review
After units complete (`0` blocking `OPEN`), dispatch fresh `b3-reviewer` (+ triggered `b3-{architecture,security,performance}-reviewer` concurrently in `SHARED_READ_ONLY`, keeping discovery independent before sharing conclusions) with 1L `context_hint:` on `contract_files`, interfaces, error propagation, transactions, security boundaries, dependency changes, and cross-unit duplication. `cross_unit_tree_hash`, `final_review_tree_hash`, and ledger-level `specialist_tree_hash` bind to **all `review_files` + risk-bearing `noise_files`** — any edit to any reviewed unit (contract or non-contract) or risk-bearing noise artifact invalidates L3/final/specialist review until re-reviewed. Parent reconciles every live inventory `required_behavioral_dims` against unit and cross-unit evidence. Block missing or `UNVERIFIED` coverage; accept only permitted `N_A(<reason>)` per `review-quality.md` (never for `HIGH`/`CRITICAL` security/trust/integrity dimensions). Record `--action update --cross-unit-status REVIEWED`, `--behavioral-coverage`, and `--final-review-status REVIEWED` (plus ledger-level `--specialists` or exact-path non-waiver `--rationale`, and optional `--receipt-path`, on 0-unit risk-bearing noise-only ledgers; `review_independence=INDEPENDENT`, anti-anchored cumulative discovery per `review-quality.md` §7 when `final_review_required=true`). Reuse an existing independent review only when candidate SHA/tree, scope, freshness, `INDEPENDENT`, and behavioral coverage remain sufficient.

### Level 4 — Final Fail-Closed Quality Gate
Run `b3 guard review-ledger --action check --ledger-path ...` (re-run `mechanical-check` / `symbol-check` **only** if edits occurred since the last guard check; never re-run full `diff-scope` after L0 `review-inventory`). Triage `exit 2` blockers and `exit 0` advisories per [`strategy.md`](strategy.md) §0.1 (`Guard`):
- Verifies complete live coverage, safety ceilings above, no `size_class` escalation (`LEDGER_STALE`), unchanged `target_ref`->`target_sha`, all units `REVIEWED` with `0` `OPEN`/unverified `FIXED`, fresh `unit_tree_hash`+`cross_unit_tree_hash`, live `risk_level` + specialist compliance, and `target_sha`-bound `verify_receipt` (`HIGH`/`CRITICAL` code units).
- **Resume after interruption:** read `ledger.md`, run `b3 guard review-ledger --action check` to identify `PENDING`/`INCOMPLETE`/`STALE` units invalidated by changed files, shared contracts, or risk changes, and re-run only invalidated/unreviewed units plus Level 3 when needed.
- Exhausted/over-cap ledger, missing receipt/tool failure, stale unit, or incomplete mandatory coverage -> **`INCOMPLETE` or `BLOCKED`** (never `PASS` from silence); exact-cap completed evidence follows the [charge contract](spec.md#ledger-charge-accounting).
