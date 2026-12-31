# Orchestrator procedure

**Trigger:** `commands/b3-review-loop.md`/`/b3-ship` Review. **Guard->Review->Fix->Verify->fresh Review** to gate/`STUCK`/cap.

**Orchestrator:** dedup; sole result; review/fix separate. `hierarchical.md` (L+) & `convergence.md` (S0/trajectories/Bugbot) on demand; defer `spec`/`sizing`/`models.md`.

## Dispatch (`b3-*` only)

- Loads: `dispatch-naming.md` 1x/loop; `references/context-routing.md` <=1x/loop (`tools=native cache=none` skips); 1L `context_hint:`; no nesting.
- **Reviewer:** fresh `b3-reviewer`+specialists (`agents/b3-reviewer.md`; `review-quality.md` MEDIUM+/final/multi-view/follow-up); `SHARED_READ_ONLY`; risk!=size:
  - `LOW`: 0-tok checks+`b3-reviewer` (+parent `bugbot` if on).
  - `MEDIUM`: `b3-reviewer`+triggered `b3-{security,architecture,performance}-reviewer`.
  - `HIGH`: `b3-reviewer`+specialists+contract/dep.
  - `CRITICAL`: deep review+mandatory specialists (0 waiver)+cross-boundary `FULL` `verify-run`.
- **Fixer:** reuse `impl_agent` until Tier-1->`agents/b3-fixer.md`; standalone `b3-fixer`; `verification/SKILL.md` on demand; parallel disjoint fixes (`check-wave --partition`+`mechanical-check`); same-agent review+fix->`SINGLE_AGENT_LIMIT`.
- Run: `resolve-run`/`new-run`->{RUN_DIR}; `review-loop/<slug>/`,`evidence/`,`logs/`; Rev<=25L/Fix<=20L; `--behavioral-coverage`/`--final-review-status`.

## 0. Guard/size/risk/status

1. **Guard:** known L+/req ledger: `review-inventory`; else `diff-scope` (both --base-sha, no HEAD~1); promote->inventory; Iter 2+ `diff-scope --prev-sha`; require `mechanical-check` (--base-sha,--allowed-paths,--protected-paths,--obsoletes)+`symbol-check` (refactor/gaps); skip Iter-1 guards & lint if fresh base/HEAD/tree/scope/options ([`static-analysis.md`](../workflows/references/static-analysis.md)). Empty->`INCOMPLETE`; `CLEAN_AFTER_FIX`->§1 `delta_files`. `exit 2` blocks (`MECHANICAL_FINDINGS`/`SYMBOL_FINDINGS` `dangling_refs`; `safety_hits`->`BLOCKED`; note FP proof); `exit 0` advisories+lint->review.
2. **Sizing:** `size_class`/`[review.sizing]`: `NOISE_ONLY` no ledger trigger->green else §1; `XS|S|M`->§1 (`review.max_iterations` def5); L/XL/XXL->§2. Ledger required: L+/effective `HIGH`/`CRITICAL`/`final_review_required=true`/`bugbot=required`/existing ledger; cov L+/HIGH/CRITICAL/final-req; final+INDEPENDENT if req; else optional.
3. **Statuses (`R001`..):** `OPEN`=blocking `CONFIRMED` (`CRITICAL|HIGH|MEDIUM`,`CONFIRMED REDUNDANCY`,proven overengineering,hot `EVIDENCED RISK`); `FIXED`=unverified (`VERIFIED`/`CLOSED`); `REJECTED`=`FALSE_POSITIVE`; `ACCEPTED`=`INTENTIONAL COMPLEXITY`/OOS; `SPECULATIVE`=nonblocking; `UNKNOWN`=unproven.

## 1. XS / S / M - full-PR

1. **Reviewer:** Required ledger: [preflight](hierarchical.md#manual-capacity-planning); [`review-ledger --action init` or resume](spec.md#ledger-charge-accounting). Fresh: target/OPEN/invariants, `recommended_perspectives`, `required_behavioral_dims`, evidence, `context_hint:`. `S0` full; `delta_files`/pre/post behavior/affected callers/contracts/new defects. Reuse proven unchanged; MCP fail->native.
2. **Gate:** If required: `review-ledger --action update` unit status/receipt/specialists, required coverage; 0-unit risk-bearing noise: applicable ledger cov/final/specialists|valid rationale (`review-quality.md`), no `--unit-id`; benign LOW Bugbot/ledger-only: no extras; fresh anti-anchored `--final-review-status REVIEWED`+`INDEPENDENT` if final req; exact-cap complete OK; no auto-raise/reset. pre-PASS incl reuse `review-ledger --action check`=`LEDGER_GATE_PASS`. `verify-run` 0/no edits skips `verify-check` else `verify-check` (`--expected-scope` CRITICAL/full) or `verify-run --reuse-from auto|<csv>`. `OPEN`=0+`VERIFY_VALID`+risk/coverage/Bugbot full-PR evidence->`PASS`. Red->`FAIL`; bad/stale receipt/tool fail->`INCOMPLETE`; `SINGLE_AGENT_LIMIT`->`INCOMPLETE`, cannot emit `PASS` on `HIGH`/`CRITICAL`->blocks `auto_merge`.
3. **Breaker (`convergence.md`):** 2x same finding->rewrite/fresh `b3-fixer`; 2x class/late `S0`->root cause/design; loop/cap/oscillation->`STUCK`/`INCOMPLETE` (`FAIL` if blockers).
4. **Fix+Verify:** pre-Fix `snapshot`; sweep `OPEN` root cause/9 siblings (`check-wave --partition`; Delete->Simplify->Optimize); `LOCAL` `verify-run` (`delta_files`+configs; `FULL` on config/risk; skip dupe lint); loop §0.1 (`--prev-sha`)+fresh review.

## 2. L / XL / XXL — hierarchical L0–L4 (`hierarchical.md`)

1. Reuse matching inventory or L0 (unsafe->PARTITION_INCOMPLETE)+[init](spec.md#ledger-charge-accounting) (12 L/XL,XXL>=24 scaled); Split separable; no skipped units.
2. **L1-L3:** L1 if `l1_specialists != none` (else `l1_skip_rationale`); L2 frozen cohorts before edits (`SHARED_READ_ONLY`, adaptive, single-writer ledger, max 3/unit); L3 cross-unit post-integration (max 2)+`verify-run` after code waves.
3. **L4 Gate:** `review-ledger --action check`=`LEDGER_GATE_PASS`; ref drift/stale receipt/missing/oversize unit/bad CRITICAL waiver/tamper/cap->`INCOMPLETE`/`BLOCKED`.

## 3. Report

`size_class`+`risk_level`, units/ledger/iters/findings/receipts/skips, `review_independence`, `PASS|FAIL|STUCK|INCOMPLETE|BLOCKED`; PR verified only (`pr-feedback/SKILL.md`).
