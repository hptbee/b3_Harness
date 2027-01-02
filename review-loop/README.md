# Review loop

| Piece | File | Runtime load |
| --- | --- | --- |
| Procedure | [`strategy.md`](strategy.md) | **Load on `/b3-review-loop` and `/b3-ship` Review** (self-sufficient for `XS`/`S`/`M`) |
| Large / XXL | [`hierarchical.md`](hierarchical.md) | **Load procedure only** for L/XL/XXL; [capacity planning](hierarchical.md#manual-capacity-planning) on demand for any ledger-required scope |
| Contract / Sizing / Slots | [`spec.md`](spec.md), [`sizing.md`](sizing.md), [`models.md`](models.md) | **Reference only** — do not load on normal runs unless disambiguating an edge case |
| Two-model / `model:` overrides (Cursor / Antigravity) | [`../adapters/cursor/README.md`](../adapters/cursor/README.md), [`../adapters/antigravity/README.md`](../adapters/antigravity/README.md) | Optional personal TOML host `model:` materialization |
| Invoke / Roles | `commands/b3-review-loop.md`, `agents/*.md` | Entry command & isolated subagent roles |

**Context discipline:**
1. Load `strategy.md` (hierarchical procedure only for L/XL/XXL; capacity planning also for required smaller ledgers); 6 T-shirt sizes + decoupled `risk_level`, Iteration 2+ `--prev-sha` delta rules, `impl_agent` resume, `verify-run`/`verify-check` & `review-ledger --action check` gates, 2-tier circuit breaker, and `SINGLE_AGENT_LIMIT` honesty live there.
2. Follow [strategy](strategy.md) for matching guard/inventory reuse, delta diff-scope, mechanical-check, applicable symbol-check (refactor/gaps) and ledger preflight. No unconditional duplicate full guard.
3. Pass file paths + active (`OPEN` / unverified `FIXED`) findings + 1-line `closed:` IDs to subagents; subagents obey strict line caps (`≤ 25` lines Reviewer, `≤ 20` lines Fixer).

Visual diagrams: [`../docs/ship-and-review-guide.md`](../docs/ship-and-review-guide.md).
