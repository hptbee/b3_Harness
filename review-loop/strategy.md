# Orchestrator procedure

**Trigger:** `commands/b3-review-loop.md` or `/b3-ship` `Review`. Loop **Guard->Review->Fix->Verify->fresh Review** until gate, `STUCK`, or cap.

**Orchestrator:** never review+fix in 1 pass; merge findings; **alone** emit `PASS`|`FAIL`|`STUCK`|`INCOMPLETE`|`BLOCKED`. Load [`hierarchical.md`](hierarchical.md) (`L`/`XL`/`XXL`) & [`convergence.md`](convergence.md) (`S0`/trajectories/`bugbot`) on demand; skip `spec`/`sizing`/`models.md` normally.

## Roles & dispatch (`b3-*` roles only)

- **Lean loads:** [dispatch](../workflows/references/dispatch-naming.md) (1x/loop, incl. `.b3/config.toml`); [context-routing](../workflows/references/context-routing.md) `<=1x/loop` if triggered (`tools=native cache=none` skips). 1L `context_hint:`; cache IDs; 0 nested subagents.
- **Reviewer (`b3-reviewer` + specialists):** fresh, read-only; `agents/b3-reviewer.md` self-contained (skip `code-review/SKILL.md`/`review-template.md`). `SHARED_READ_ONLY` fan-out; `risk_level` != size:
  - `LOW`: 0-tok checks + 1 `b3-reviewer` (+ parent `bugbot` if enabled).
  - `MEDIUM`: `b3-reviewer` + triggered specialist (`b3-{security,architecture,performance}-reviewer`).
  - `HIGH`: `b3-reviewer` + specialists + contract/dep review.
  - `CRITICAL`: deep review + mandatory specialists (0 waiver) + cross-boundary `FULL` `verify-run`.
- **Fixer:** reuse `impl_agent` until Tier-1->`agents/b3-fixer.md` (`verification/SKILL.md` on demand); standalone->`b3-fixer` (`OPEN`+targets+`verify_cmd`). Disjoint fixes concurrent (`check-wave --partition`+`mechanical-check`)+`LOCAL`/`BATCH` verify. Hat-change->`review_independence: SINGLE_AGENT_LIMIT`.
- **State:** `resolve-run`/`new-run` -> `{RUN_DIR}`; store ledger in `{RUN_DIR}/review-loop/<slug>/`, receipts `evidence/`, logs `logs/`. Replies: Reviewer `<=25L`, Fixer `<=20L` (`<=35L` logs).

## 0. Target, Guard, Size × Risk & Status

1. **Guard:** Iter 1+ (`--prev-sha` Iter 2+) run `diff-scope` (`--base-sha`; never `HEAD~1`; known `L+`->once via `review-inventory`)+`mechanical-check` (`--base-sha`,`--allowed-paths`,`--protected-paths`,`--obsoletes`)+`symbol-check` (refactors/gaps); skip Iter-1 guards & lint on fresh same-tree/`HEAD`/scope outputs ([`static-analysis.md`](../workflows/references/static-analysis.md)). Empty->`INCOMPLETE`; `CLEAN_AFTER_FIX`->§1 `delta_files`. `exit 2` blocks (`MECHANICAL_FINDINGS`/`SYMBOL_FINDINGS` `dangling_refs`; `safety_hits`->`BLOCKED`; proven FP noted). Surface `exit 0` `MECHANICAL_ADVISORY`/`SYMBOL_ADVISORY`+lint to Reviewer.
2. **Sizing:** authoritative `size_class` from `diff-scope`/`review-inventory` (`[review.sizing]`): `NOISE_ONLY` (`files=0`+checks `PASS`); `XS|S|M`->**§1** (`max=review.max_iterations`,def 5); `L|XL|XXL`->**§2** (`hierarchical.md`).
3. **Statuses (`R001`..):** `OPEN`=blocking `CONFIRMED` (`CRITICAL|HIGH|MEDIUM`,`CONFIRMED REDUNDANCY`,evidenced overengineering,hot `EVIDENCED RISK`); `FIXED`=unverified (`VERIFIED`/`CLOSED`); `REJECTED`=`FALSE_POSITIVE`; `ACCEPTED`=`INTENTIONAL COMPLEXITY`/OOS; `SPECULATIVE`=non-blocking; `UNKNOWN`=unproven.

## 1. XS / S / M — full-PR loop (max 5 iterations)

1. **Reviewer:** fresh pass + 1L `context_hint:`—Iter 1 full diff (`S0`, `convergence.md`); Iter 2+ delta (`delta_files`+callers+`OPEN`+contracts+residue). Collect required reviews first; MCP fail->native fallback, never false `PASS`.
2. **Gate:** skip `verify-check` after `verify-run` `0` w/ 0 edits, else `verify-check` (`--expected-scope` on `CRITICAL`/full) or `verify-run --reuse-from auto|<csv>` (`REUSE`); `OPEN`=0 + `VERIFY_VALID` + risk/Bugbot gate -> `PASS` (`FAIL` on red; `INCOMPLETE` on bad/stale receipt, tool fail, or `SINGLE_AGENT_LIMIT`, which cannot emit `PASS` on `HIGH`/`CRITICAL` -> blocks `auto_merge`).
3. **Breaker (`convergence.md`):** (a) 2x same finding->rewrite/fresh `b3-fixer`; (b) 2x same class/late `S0`->`Scope`/design; stop oscillation/`STUCK`/`INCOMPLETE` on loops/cap (`FAIL` if blockers).
4. **Fix+Verify:** pre-Fix `snapshot`, sweep `OPEN` by root cause/siblings (`check-wave --partition`; Delete->Simplify->Optimize), `LOCAL` `verify-run` (`delta_files`+configs; `FULL` on config/risk; skip dupe lint), loop §0.1 (`--prev-sha`)+fresh Reviewer.

## 2. L / XL / XXL — hierarchical L0–L4 (`hierarchical.md`)

1. Reuse fresh §0.1/caller `review-inventory`, else run it once (L0;`PARTITION_INCOMPLETE` if unsafe)+`review-ledger --action init` (`--max-concurrency`,`passes_used`,def `12` L/XL,`24` XXL); split if separable; never skip units.
2. **L1–L3:** L1 if `l1_specialists != none` (else `l1_skip_rationale`); L2 `SHARED_READ_ONLY` units (adaptive `dispatch-naming.md`, single-writer ledger, max 3/unit); post-integration L3 cross-unit (max 2) + `verify-run` after parallel code waves.
3. **L4 Gate:** `review-ledger --action check`=`LEDGER_GATE_PASS`; moved ref, stale receipt, missing/oversized unit, bad `CRITICAL` waiver, pass tamper, or cap -> `INCOMPLETE`/`BLOCKED`.

## 3. Stop & report

Report `size_class`+`risk_level`, units/ledger, iters, findings, receipts, skip rationale, `review_independence`, outcome (`PASS|FAIL|STUCK|INCOMPLETE|BLOCKED`). PR post: verified only (`pr-feedback/SKILL.md`).
