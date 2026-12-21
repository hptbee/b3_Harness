# Adaptive PR sizing & Risk classification

Classify **both Size and Risk before** the first review. Size governs **partitioning & context**. Risk governs **review depth, specialists & verification**. Never infer risk from LOC alone.

## T-shirt size classes

`b3 guard diff-scope` / `b3 guard review-inventory` (resolving `[review.sizing]` from `config.toml` / `src/config.rs`, see [`../docs/configuration.md`](../docs/configuration.md)) measures changed `review_files` (`files`) and added + deleted lines (`lines`, excluding `noise_files` & `.b3/ship/`) and picks the smallest matching tier:

| Size | Scope Band | Workflow |
| --- | --- | --- |
| **XS** | Smallest resolved `[review.sizing]` band | Lean full-diff loop ([`strategy.md`](strategy.md) §1) |
| **S** | Small resolved `[review.sizing]` band | Standard full-diff loop (`strategy.md` §1) |
| **M** | Medium resolved `[review.sizing]` band | Full-PR risk-aware loop (`strategy.md` §1) |
| **L** | Large resolved `[review.sizing]` band | Cohesive unit loops + cross-unit ([`hierarchical.md`](hierarchical.md)) |
| **XL** | Very large resolved `[review.sizing]` band | Coalesced `<= 4` units + deeper contracts (`hierarchical.md`) |
| **XXL** | Exceeds `xl_max_*` thresholds | Dynamic hierarchical L0–L4, adaptive concurrency (`hierarchical.md`) |

Special deterministic states: `NOISE_ONLY` (`0` review files, non-empty noise), `EMPTY_DIFF` (exit `2`, no target -> `UNKNOWN / INCOMPLETE`), `CLEAN_AFTER_FIX` (delta present after prior snapshot -> §1 verification before `PASS`).

## Decoupled Risk classification (`LOW | MEDIUM | HIGH | CRITICAL`)

Run `b3 guard diff-scope` (or `b3 guard review-inventory`) for deterministic signals, supplemented by reviewer judgment with recorded evidence (never silently downgrade uncertain risk):

- **CRITICAL:** auth/authn/authz/security/secrets/trust boundaries (directory or filename paths and content signals), security-sensitive filesystem or Git ops, destructive DB migrations (`DROP`/`TRUNCATE`), or exploit primitives.
- **HIGH:** DB schema/migrations/transactions, public APIs/shared contracts, concurrency/caching/async state, latency-critical/rendering/query hot paths, or wide multi-module blast radius (`>= 4` modules + contracts).
- **MEDIUM:** multi-file/medium behavioral code, generated code requiring provenance check, or 3+ module changes without higher triggers.
- **LOW:** docs-only (any size, e.g., 25k LOC `docs/*.md`), test-only, lockfiles, or isolated trivial code (`<= 1` file, `<= 100` LOC) with zero risk signals.

## Size × Risk Dispatch Matrix (existing `b3-*` roles only)

`b3 guard diff-scope` and `b3 guard review-inventory` also emit deterministic `recommended_perspectives` (`A..E`), `required_behavioral_dims` (subset of the 15 canonical dimensions), `final_review_required`, and `final_review_triggers` (preserving the lightweight `XS`/`S` + `LOW` fast path without mandatory extra specialists or ledgers).

See [`strategy.md`](strategy.md) (`Roles & dispatch`, §1) for `XS`/`S`/`M` risk routing and [`hierarchical.md`](hierarchical.md) (Levels 0–4) for `L`/`XL`/`XXL` specialist, receipt, and ledger rules (on `CRITICAL`, self-declared waivers are disabled and `verify-run` is mandatory across all sizes).

## Partitioning rules (`L` / `XL` / `XXL`)

- Unit = one **logical module/feature slice** (handlers + domain + matching tests); never split arbitrarily by LOC (`300L` chunks) or create 1-class/1-test-file crumbs.
- `L` / `XL` PRs are cohesively coalesced to `<= 4` logical units; `XXL` uses dynamic unit count with adaptive concurrency (`dispatch-naming.md`). Oversized units (exceeding `review.max_loc_per_unit` / `review.max_files_per_unit` in `src/config.rs`) are subdivided by `b3 guard review-inventory` using deeper directory hierarchy, contract files, feature tokens, and dependency imports; fail `PARTITION_INCOMPLETE` if safe cohesive partitioning is impossible.
- Recommend PR split when multi-feature units are independently mergeable (`split_recommended=true`); if un-splittable, execute hierarchical review without silently skipping any unit.
