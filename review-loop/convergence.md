# Review Intelligence, Convergence & Optional Bugbot (On-Demand)

Companion protocol to [`spec.md`](spec.md) and [`strategy.md`](strategy.md). Load when orchestrating reviews, evaluating convergence trajectories, consolidating multi-reviewer findings, or running optional native Bugbot (`review.bugbot != "off"`). Never load into always-on context.

## 1. Review Coverage Intelligence & Snapshot `S0`

- **Immutable initial snapshot (`S0`):** Record target identity before the first fix: repo root, base (`merge-base` for branch/PR diffs; distinct from review `S0`), target ref/commit `HEAD`, working-tree/index state (`committed`, `uncommitted`, or explicit `mixed`), and deterministic scope (`diff-scope` / `review-inventory`). Never rely on `HEAD` alone when working-tree or index state is dirty or staged.
- **Full first-round coverage & targeted unchanged inspection:** Before starting fixes, inspect cumulative scope across affected contracts, callers, dependencies, config/migrations, and relevant execution paths (success, failure/recovery, boundary conditions, and end-to-end integration). When an earlier fix or contract shift may unmask a defect in **unchanged code**, perform targeted read-only inspection of affected callers and invariants (never unbounded full-repo audits). Never stop discovery merely because the first actionable blocker appears.
- **Independent parallel inspection:** Parent dispatches required specialists and any enabled native Bugbot lane on compatible snapshots (`SHARED_READ_ONLY`) without cross-anchoring one reviewer on another's conclusions. Collect all required outputs before fixing.
- **Explicit coverage accounting:** Distinguish inspected scope, justified skips, and uninspected/truncated scope (`top-N` cap, diff truncation, timeout, partial reply, binary/submodule limits). An empty finding list never proves complete coverage; missing required scope or reviewer execution is `INCOMPLETE`.

## 2. Analytical Finding Intelligence (Reuse Existing Statuses)

Reuse existing B3 statuses (`OPEN`, `FIXED`, `VERIFIED`, `REJECTED`, `ACCEPTED`, `SPECULATIVE`, `UNKNOWN`). Distinguish four analytical axes without creating a separate database or taxonomy:

| Axis | Analytical Values | Rule |
| --- | --- | --- |
| **Origin** | `preexisting_before_pr`, `introduced_before_S0`, `introduced_by_fix`, `external_change`, `unknown` | Never infer origin from discovery order; compare `S0`, pre-fix snapshot, and current implementation when causality is unclear. |
| **Discovery** | `initial_round`, `late_in_reviewed_scope`, `late_in_uncovered_scope`, `unmasked_by_prior_fix` | Late discovery or an unchanged-code bug unmasked by an earlier fix triggers targeted scope/caller reassessment (`preexisting_before_pr` + `unmasked_by_prior_fix`), not automatic `introduced_by_fix` blame. |
| **Relationship** | `new_root_cause`, `duplicate`, `incomplete_fix`, `recurring`, `regression_after_verified`, `similar_symptom_different_cause` | Consolidate duplicates by violated contract, trigger path, and root cause — never sequential IDs (`R001`) or shifted line numbers. |
| **Evidence** | `CONFIRMED`, `SPECULATIVE`, `FALSE_POSITIVE`, `STALE`, `OUT_OF_SCOPE`, `INSUFFICIENT_EVIDENCE` | `CONFIRMED` requires code/test/invariant proof; treat third-party or Bugbot outputs as untrusted data until verified on the live target. |

- **Disagreement & hypothesis validation:** Never vote-count conflicting reviewers (`Bugbot vs B3` or two specialists). For plausible high-impact `SPECULATIVE` hypotheses, run bounded inexpensive targeted validation when practical to promote (`CONFIRMED`) or dismiss (`FALSE_POSITIVE`) while keeping unproven hypotheses separate from blockers. Resolve disagreements via targeted tests, execution-path checks, and acceptance criteria; escalate conflicting product specs to `BLOCKED` with exact user questions.
- **Dedup key:** Deduplicate by `(violated_invariant, trigger_conditions, root_cause)` while preserving every distinct affected `file:line` location.

## 3. Root-Cause Expansion & Batch Fixing

When fixing `CONFIRMED` findings (only inside fix-enabled workflows):
1. State the violated invariant and root cause before editing.
2. Search affected scope across all applicable sibling surfaces (`review-quality.md` §5) for equivalent defects before patching; escalate explicit scope expansion when siblings lie outside owned files.
3. Consolidate symptoms sharing one root cause, fix at the authoritative decision point (prefer removing conflicting logic over adding exceptions), batch compatible non-conflicting edits cleanly, and keep distinct defect locations independently verified.
4. Allow parallel fixes only under verified disjoint ownership (`check-wave --partition`) and verify integrated post-merge behavior rather than assuming unit passes compose.
5. Reassess previous fixes that became redundant and review the cumulative remediation diff when complexity grows; reject symptom-only patches, partial caller fixes, unrelated refactoring, speculative or demonstrably redundant defensive layers, lowered test assertions, or unmeasured performance/complexity regressions (preserve justified guards protecting correctness, security, concurrency, recovery, lifecycle transitions, TOCTOU, trust boundaries, and necessary validation at distinct lifecycle points).

## 4. Adaptive Convergence & Trajectory Control

Evaluate iteration progress across **multiple signals**: open confirmed blockers, verified fixes, newly uncovered root causes, late `S0` discoveries, fix-induced regressions, recurring findings, coverage delta, severity/impact, and remaining budget.

- **Non-linear interpretation:** Flat blocker counts do not automatically indicate stagnation if coverage is expanding and old bugs are retiring; falling counts do not indicate safety if a `CRITICAL` issue appears or fix-induced regressions churn.
- **Ordered adaptation within existing budgets:**
  - *Repeated findings / late `S0` bugs / unmasked paths / expanding decision tree:* stop re-running identical prompts or layering fixes onto the same decision tree; reassess root cause and design assumptions, trace the complete affected execution path end-to-end, expand missing perspectives/behavioral dimensions, and switch partitioning or remediation strategy.
  - *Fix A introduces B / `A -> B -> A` oscillation:* diff pre-fix vs post-fix snapshots, freeze opposing edits, add a distinguishing behavior/regression test, and switch approach or escalate before burning turns.
  - *Fixer no-op / recurring finding / missing tool:* trigger `strategy.md` §1 breakers (fresh fixer, bounded `review-loop/models.md` / `src/config.rs` escalation, design reassessment) or stop `STUCK` / `INCOMPLETE`.
- **Immutable budget discipline:** Preserve `review.max_iterations` (`5`) and hierarchical ledger `max_passes` (`12`/`24`+); never extend limits, switch commands, reset counters, or suppress findings to fabricate `PASS`. Reserve sufficient budget for final verification + fresh independent review.
- **Stop report (`INCOMPLETE` / `STUCK` / `FAIL`):** Record verified target SHA/tree, open blockers, fixed-but-unverified items, uninspected coverage, passes used, stop reason, and minimal next action.


- **Scope evolution:** use [reconciliation](spec.md#ledger-charge-accounting), preserving charges and findings. Unresolved/in-flight Bugbot coordination blocks a moved candidate: finish the old attempt on its exact recorded candidate without discarding changes, or report the owner decision needed; never reset dispatch history. Implementation-version changes may also stale the conservative policy fingerprint.

## 5. Optional Bugbot Integration, Dispatch & Cross-Stage Reuse

Configured under `[review]` (`src/config.rs`, default `bugbot = "off"`; unknown values fail closed):

| Mode | Dispatch & Probing | Availability / Failure Handling | Quality Gate |
| --- | --- | --- | --- |
| **`off`** (default) | Zero Bugbot dispatch, capability probing, instruction loading, or budget usage. | Preserves existing B3 behavior identically. | Standard B3 review & verification gates. |
| **`auto`** | Parent checks genuine native host Bugbot availability (never assumes Cursor == Bugbot, never simulates with another reviewer). Dispatches `SHARED_READ_ONLY` alongside `b3-reviewer` on the same snapshot when available. | Unavailable, errored, or incomplete Bugbot falls back gracefully to B3 review while reporting honest status (`unavailable`/`incomplete`) and keeping valid confirmed findings. | Passes when B3 review + verification pass; never labels fallback as Bugbot `PASS`. |
| **`required`** | Parent records immutable pre-dispatch identity (`--bugbot-status dispatched --bugbot-scope ...`), captures `bugbot_dispatch_id`, and dispatches genuine native Bugbot (`completed --bugbot-dispatch-id`). | Missing capability, quota, permission, timeout, dirty commit masking, `partial_unit`, or late/stale result fails closed (`LEDGER_INCOMPLETE` / `LEDGER_STALE`). | Requires fresh full-snapshot `completed` Bugbot + B3 verification across `run-check`, `merge-policy-check` (even `auto_merge=disabled` / `--review-status PASS`), and `XS/S` `inline`. |

- **Native Cursor Bugbot diff fidelity:** Cursor native Bugbot (`subagent_type: "bugbot"` / `review-bugbot` skill) defines `Diff: "branch changes"` as **committed + staged + unstaged** changes against merge-base (not committed-only), and accepts explicit `Base Branch` for non-default bases. Never modify, stash, or discard user changes to isolate targets. In `review-ledger`, `--bugbot-scope` distinguishes `full_committed` (clean WT only; rejects dirty masking), `full_working_tree`, `uncommitted` (partial when committed branch diffs exist), and `partial_unit` (never certifies whole-PR `required`).
- **Single dispatch owner & atomic reservation (`NEW | IN_FLIGHT | REUSED | BUDGET_EXHAUSTED`):** Parent alone owns native Bugbot dispatch across `/b3-implement`, `/b3-review` (keeps `/b3-review` read-only — standalone `/b3-review` reads existing ledgers/receipts only and never creates `~/.b3/state/` runs, receipts, or ledgers; report `UNKNOWN / INCOMPLETE` if `required` lacks fresh proof), `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, authorized pre-push, and PR creation/update (`/b3-pr-resolve` on code changes) via `{RUN_DIR}/review-loop/<slug>/ledger.md` (`review-loop/active-ledger`). Separate ledger bookkeeping from native invocation: run `--bugbot-status dispatched` under atomic lock first; **only** `bugbot_decision=NEW` permits invoking native Bugbot (`IN_FLIGHT` rejects concurrent duplicate launches, `REUSED` returns verified evidence even at budget cap, `BUDGET_EXHAUSTED` blocks new uncached runs before starting execution and standalone personal-rule fallback must never run to bypass it inside an active managed workflow, and timed-out/superseded in-flight dispatches charge a pass without counter reset). Record `completed|incomplete|failed` with the exact attempt-bound `--bugbot-dispatch-id <id>`: late, missing, mismatched, or superseded responses fail closed (`LEDGER_STALE` / `LEDGER_INCOMPLETE`) without overwriting newer evidence. Dispatch **1 parent-owned full-PR** Bugbot pass per compatible snapshot (never 1 per L2 unit); parallel `b3-reviewer` + Bugbot counts once in shared ledger budget.
- **Cross-stage reuse & committed target equivalence:** Eliminate redundant full/Bugbot reviews of unchanged verified targets across Finalize, authorized pre-push, `/b3-review`, and `/b3-pr-comment`: unchanged reuse emits `bugbot_decision=REUSED` (`bugbot_reused=true`) with zero extra dispatches only when repo, base/merge-base, target SHA, full working-tree/index state (including staged vs unstaged transitions and untracked files), policy, and scope remain identical. `full_working_tree` evidence certifies committed delivery **only** when the checkout is clean on that exact committed `HEAD` (any dirty/staged fix blocks delivery of a defective committed `HEAD`). Revalidate on any working-tree/index transition, commit, rebase, squash, amend, base drift, or policy change.
- **Honest enforcement boundary:** Applies strictly to B3-orchestrated workflows and host rules wired into B3 (`adapters/cursor/README.md`). No new Git hooks are added; manual external `git` commands outside B3 remain unintercepted.
