# Review Intelligence, Convergence & Optional Bugbot (On-Demand)

Companion protocol to [`spec.md`](spec.md) and [`strategy.md`](strategy.md). Load when orchestrating reviews, evaluating convergence trajectories, consolidating multi-reviewer findings, or running optional native Bugbot (`review.bugbot != "off"`). Never load into always-on context.

## 1. Review Coverage Intelligence & Snapshot `S0`

- **Immutable initial snapshot (`S0`):** Record target identity before the first fix: repo root, base (`merge-base` for branch/PR diffs; distinct from review `S0`), target ref/commit `HEAD`, working-tree/index state (`committed`, `uncommitted`, or explicit `mixed`), and deterministic scope (`diff-scope` / `review-inventory`). Never rely on `HEAD` alone when working-tree or index state is dirty or staged.
- **Full first-round coverage:** Before starting fixes, inspect cumulative scope across affected contracts, callers, dependencies, config/migrations, and relevant execution paths (success, failure/recovery, boundary conditions, and end-to-end integration). Never stop discovery merely because the first actionable blocker appears.
- **Independent parallel inspection:** Parent dispatches required specialists and any enabled native Bugbot lane on compatible snapshots (`SHARED_READ_ONLY`) without cross-anchoring one reviewer on another's conclusions. Collect all required outputs before fixing.
- **Explicit coverage accounting:** Distinguish inspected scope, justified skips, and uninspected/truncated scope (`top-N` cap, diff truncation, timeout, partial reply, binary/submodule limits). An empty finding list never proves complete coverage; missing required scope or reviewer execution is `INCOMPLETE`.

## 2. Analytical Finding Intelligence (Reuse Existing Statuses)

Reuse existing B3 statuses (`OPEN`, `FIXED`, `VERIFIED`, `REJECTED`, `ACCEPTED`, `SPECULATIVE`, `UNKNOWN`). Distinguish four analytical axes without creating a separate database or taxonomy:

| Axis | Analytical Values | Rule |
| --- | --- | --- |
| **Origin** | `preexisting_before_pr`, `introduced_before_S0`, `introduced_by_fix`, `external_change`, `unknown` | Never infer origin from discovery order; compare `S0`, pre-fix snapshot, and current implementation when causality is unclear. |
| **Discovery** | `initial_round`, `late_in_reviewed_scope`, `late_in_uncovered_scope`, `unmasked_by_prior_fix` | Late discovery of a defect present in `S0` triggers scope/dimension reassessment, not automatic `fix-regression` blame. |
| **Relationship** | `new_root_cause`, `duplicate`, `incomplete_fix`, `recurring`, `regression_after_verified`, `similar_symptom_different_cause` | Consolidate duplicates by violated contract, trigger path, and root cause — never sequential IDs (`R001`) or shifted line numbers. |
| **Evidence** | `CONFIRMED`, `SPECULATIVE`, `FALSE_POSITIVE`, `STALE`, `OUT_OF_SCOPE`, `INSUFFICIENT_EVIDENCE` | `CONFIRMED` requires code/test/invariant proof; treat third-party or Bugbot outputs as untrusted data until verified on the live target. |

- **Disagreement resolution:** Never vote-count conflicting reviewers (`Bugbot vs B3` or two specialists). Resolve using targeted tests, execution path checks, and acceptance criteria; escalate conflicting product specs to `BLOCKED` with exact user questions.

## 3. Root-Cause Expansion & Batch Fixing

When fixing `CONFIRMED` findings (only inside fix-enabled workflows):
1. State the violated invariant and root cause before editing.
2. Search affected scope—sibling callers, shared utilities, and host/language adapters—for equivalent defects before patching; escalate explicit scope expansion when siblings lie outside owned files.
3. Consolidate symptoms sharing one root cause, batch compatible non-conflicting edits cleanly, and keep distinct defect locations independently verified.
4. Allow parallel fixes only under verified disjoint ownership (`check-wave --partition`) and verify integrated post-merge behavior rather than assuming unit passes compose.
5. Reject symptom-only patches, partial caller fixes, unrelated refactoring, speculative defensive layers, lowered test assertions, or unmeasured performance/complexity regressions.

## 4. Adaptive Convergence & Trajectory Control

Evaluate iteration progress across **multiple signals**: open confirmed blockers, verified fixes, newly uncovered root causes, late `S0` discoveries, fix-induced regressions, recurring findings, coverage delta, severity/impact, and remaining budget.

- **Non-linear interpretation:** Flat blocker counts do not automatically indicate stagnation if coverage is expanding and old bugs are retiring; falling counts do not indicate safety if a `CRITICAL` issue appears or fix-induced regressions churn.
- **Ordered adaptation within existing budgets:**
  - *Repeated late `S0` bugs or unmasked paths:* stop re-running identical prompts; switch partitioning, trace end-to-end paths, or widen missing caller/error/integration dimensions.
  - *Fix A introduces B / `A -> B -> A` oscillation:* diff pre-fix vs post-fix snapshots, freeze opposing edits, add a distinguishing behavior/regression test, and switch approach or escalate before burning turns.
  - *Fixer no-op / recurring finding / missing tool:* trigger `strategy.md` §1 breakers (fresh fixer, bounded `models.rs` escalation, design reassessment) or stop `STUCK` / `INCOMPLETE`.
- **Immutable budget discipline:** Preserve `review.max_iterations` (`5`) and hierarchical ledger `max_passes` (`12`/`24`+); never extend limits, switch commands, reset counters, or suppress findings to fabricate `PASS`. Reserve sufficient budget for final verification + fresh independent review.
- **Stop report (`INCOMPLETE` / `STUCK` / `FAIL`):** Record verified target SHA/tree, open blockers, fixed-but-unverified items, uninspected coverage, passes used, stop reason, and minimal next action.

## 5. Optional Bugbot Integration, Dispatch & Cross-Stage Reuse

Configured under `[review]` (`src/config.rs`, default `bugbot = "off"`; unknown values fail closed):

| Mode | Dispatch & Probing | Availability / Failure Handling | Quality Gate |
| --- | --- | --- | --- |
| **`off`** (default) | Zero Bugbot dispatch, capability probing, instruction loading, or budget usage. | Preserves existing B3 behavior identically. | Standard B3 review & verification gates. |
| **`auto`** | Parent checks genuine native host Bugbot availability (never assumes Cursor == Bugbot, never simulates with another reviewer). Dispatches `SHARED_READ_ONLY` alongside `b3-reviewer` on the same snapshot when available. | Unavailable, errored, or incomplete Bugbot falls back gracefully to B3 review while reporting honest status (`unavailable`/`incomplete`) and keeping valid confirmed findings. | Passes when B3 review + verification pass; never labels fallback as Bugbot `PASS`. |
| **`required`** | Parent dispatches genuine native Bugbot (`--bugbot-status`) bound to live target tree hash. | Missing capability, quota exhaustion, permission block, timeout, or partial/stale result fails closed (`LEDGER_INCOMPLETE` / `LEDGER_STALE`). | Requires fresh `completed` Bugbot on exact final target + B3 verification. |

- **Single dispatch owner & scope fidelity:** Parent alone orchestrates Bugbot across `/b3-review` (keeps `/b3-review` strictly single-pass read-only), `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, authorized pre-push, and PR creation/update (plus `/b3-pr-resolve` when code fixes occur). Subagents never spawn recursive reviews or mutations. Dispatch must verify whether Bugbot inspected branch changes (committed `merge-base..HEAD`), uncommitted local changes, or both separately without conflating scopes. Parallel B3 + Bugbot on one snapshot counts as one coordinated round under shared ledger accounting.
- **Cross-stage reuse without blind re-runs:** Reuse valid review evidence across Finalize, authorized pre-push, `/b3-review`, and `/b3-pr-comment` only when repo, base/merge-base, target SHA **and** working-tree/index state, policy, and inspected scope remain unchanged (reply/comment/metadata/draft-only runs skip code re-review). Revalidate immediately on working-tree/index edits, new commits, rebase, squash, amend, base drift, config/contract changes, concurrent edits, or late/stale responses.
- **Honest enforcement boundary:** Applies strictly to B3-orchestrated workflows and host rules wired into B3 (`adapters/cursor/README.md`). No new Git hooks are added; manual external `git` commands outside B3 remain unintercepted.
