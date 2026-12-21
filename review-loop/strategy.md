# Orchestrator procedure

**Trigger:** `commands/b3-review-loop.md` or `/b3-ship` `Review`. Loop **Guard->Review->Fix->Verify->fresh Review** until gate, `STUCK`, or cap.

**Orchestrator:** never review+fix in 1 pass; merge findings; **alone** emit `PASS`|`FAIL`|`STUCK`|`INCOMPLETE`|`BLOCKED`. Load [`hierarchical.md`](hierarchical.md) (`L`/`XL`/`XXL`) & [`convergence.md`](convergence.md) (`S0`/trajectories/`bugbot`) on demand; skip `spec`/`sizing`/`models.md` normally.

## Roles & dispatch (`b3-*` roles only)

- **Slim loads:** [dispatch](../workflows/references/dispatch-naming.md) (1x/loop); [context-routing](../workflows/references/context-routing.md) `<=1x/loop` (`tools=native cache=none` skips). 1L `context_hint:`; 0 nested agents.
- **Reviewer (`b3-reviewer` + specialists):** fresh, read-only (`agents/b3-reviewer.md`; `review-quality.md` on `MEDIUM+`/multi-perspective/follow-up). `SHARED_READ_ONLY`; `risk_level`!=size:
  - `LOW`: 0-tok checks + 1 `b3-reviewer` (+parent `bugbot` if enabled).
  - `MEDIUM`: `b3-reviewer` + triggered specialist (`b3-{security,architecture,performance}-reviewer`).
  - `HIGH`: `b3-reviewer` + specialists + contract/dep review.
  - `CRITICAL`: deep review + mandatory specialists (0 waiver) + cross-boundary `FULL` `verify-run`.
- **Fixer:** reuse `impl_agent` until Tier-1->`agents/b3-fixer.md` (`verification/SKILL.md` on demand); standalone->`b3-fixer`. Disjoint fixes concurrent (`check-wave --partition`+`mechanical-check`). Same-agent review+fix->`SINGLE_AGENT_LIMIT`.
- **State:** `resolve-run`/`new-run`->{RUN_DIR}; ledger `{RUN_DIR}/review-loop/<slug>/`, receipts `evidence/`, logs `logs/`. Record `--behavioral-coverage` & `--final-review-status`. Replies: Rev `<=25L`, Fix `<=20L`.

## 0. Target, Guard, Size × Risk & Status

1. **Guard:** Iter 1+ (`--prev-sha` Iter 2+) run `diff-scope` (`--base-sha`; no `HEAD~1`; known `L+`->once via `review-inventory`)+`mechanical-check` (`--base-sha`,`--allowed-paths`,`--protected-paths`,`--obsoletes`)+`symbol-check` (refactors/gaps); skip Iter-1 guards & lint on fresh same-tree/`HEAD`/scope ([`static-analysis.md`](../workflows/references/static-analysis.md)). Empty->`INCOMPLETE`; `CLEAN_AFTER_FIX`->§1 `delta_files`. `exit 2` blocks (`MECHANICAL_FINDINGS`/`SYMBOL_FINDINGS` `dangling_refs`; `safety_hits`->`BLOCKED`; proven FP noted); `exit 0` advisories+lint->Reviewer.
2. **Sizing:** `size_class` (`[review.sizing]`): `NOISE_ONLY` (green); `XS|S|M`->**§1** (`max=review.max_iterations`,def 5); `L|XL|XXL`->**§2**. Ledger: `L+`/`HIGH`/`CRITICAL`/final-req/`bugbot=required` (cov: `L+`/`HIGH`/`CRITICAL`/final-req; final+`INDEPENDENT` if req).
3. **Statuses (`R001`..):** `OPEN`=blocking `CONFIRMED` (`CRITICAL|HIGH|MEDIUM`,`CONFIRMED REDUNDANCY`,evidenced overengineering,hot `EVIDENCED RISK`); `FIXED`=unverified (`VERIFIED`/`CLOSED`); `REJECTED`=`FALSE_POSITIVE`; `ACCEPTED`=`INTENTIONAL COMPLEXITY`/OOS; `SPECULATIVE`=non-blocking; `UNKNOWN`=unproven.

## 1. XS / S / M — full-PR loop (max 5 iterations)

1. **Reviewer:** Fresh reviewer gets target, open findings, invariants, `recommended_perspectives`, `required_behavioral_dims`, evidence & `context_hint:`. Cover full `S0` first (`convergence.md`), then `delta_files`, pre/post-fix behavior, affected callers/contracts & newly exposed defects. Reuse unchanged verified targets; native fallback if MCP fails.
2. **Gate:** skip `verify-check` after `verify-run` `0` w/ 0 edits, else `verify-check` (`--expected-scope` on `CRITICAL`/full) or `verify-run --reuse-from auto|<csv>`; `OPEN`=0+`VERIFY_VALID`+risk/coverage/Bugbot gate->`PASS` (`FAIL` on red; `INCOMPLETE` on bad/stale receipt, tool fail, or `SINGLE_AGENT_LIMIT`, which cannot emit `PASS` on `HIGH`/`CRITICAL`->blocks `auto_merge`).
3. **Breaker (`convergence.md`):** (a) 2x same finding->rewrite/fresh `b3-fixer`; (b) 2x same class/late `S0`->reassess root cause/design; stop oscillation/`STUCK`/`INCOMPLETE` on loops/cap (`FAIL` if blockers).
4. **Fix+Verify:** pre-Fix `snapshot`, sweep `OPEN` by root cause/9 siblings (`check-wave --partition`; Delete->Simplify->Optimize), `LOCAL` `verify-run` (`delta_files`+configs; `FULL` on config/risk; skip dupe lint), loop §0.1 (`--prev-sha`)+fresh Reviewer.

## 2. L / XL / XXL — hierarchical L0–L4 (`hierarchical.md`)

1. Reuse §0.1/caller `review-inventory`, else run once (L0;`PARTITION_INCOMPLETE` if unsafe)+`review-ledger --action init` (`--max-concurrency`,`passes_used`,def `12` L/XL,`24` XXL); split if separable; never skip units.
2. **L1–L3:** L1 if `l1_specialists != none` (else `l1_skip_rationale`); L2 `SHARED_READ_ONLY` units (adaptive `dispatch-naming.md`, single-writer ledger, max 3/unit); post-integration L3 cross-unit (max 2)+`verify-run` after parallel code waves.
3. **L4 Gate:** `review-ledger --action check`=`LEDGER_GATE_PASS`; moved ref, stale receipt, missing/oversized unit, bad `CRITICAL` waiver, pass tamper, or cap->`INCOMPLETE`/`BLOCKED`.

## 3. Stop & report

Report `size_class`+`risk_level`, units/ledger, iters, findings, receipts, skips, `review_independence`, outcome (`PASS|FAIL|STUCK|INCOMPLETE|BLOCKED`). PR: verified only (`pr-feedback/SKILL.md`).
