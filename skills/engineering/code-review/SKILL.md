---
name: code-review
description: "Single evidence-based review pass on a diff/PR (arch, correctness, security, perf, residue, tests). Not fixing or full review-loop."
---

# Code review

Single-pass read-only review on a defined change (never auto-fix, escalate to loop, or create `~/.b3/state/` runs/receipts/ledgers). Shared standards: [`references/review-quality.md`](references/review-quality.md). Loops: `review-loop/strategy.md`; `S0`, lineage, Bugbot: `review-loop/convergence.md`.

## Procedure

1. **Scope (delta-first)** — target (`delta_files`+callers Iter 2+); empty/wrong→`UNKNOWN / INCOMPLETE`. Skip noise:
   - **Pinned diff (local/PR):** `review-inventory` for known `L+`, else `diff-scope` (require inventory if `L+`). Reuse matching guards; `PARTITION_INCOMPLETE`→`INCOMPLETE`. Require `mechanical-check` (+`symbol-check` refactors). `NOISE_ONLY` needs green checks for `PASS`. Consume `risk_level`, `recommended_perspectives`, `required_behavioral_dims`, `final_review_required`. Triage via [`references/residue-checklist.md`](references/residue-checklist.md).
   - **GitHub PR (`#<id>`/URL):** [`references/github-pr-review.md`](references/github-pr-review.md) (pinned base/head, noise-filtered).
   - **Baseline audit (`/b3-audit`):** [`references/baseline-audit.md`](references/baseline-audit.md) (empty diff OK; never fake diff).
   - **Post (`--post`):** read-only default; authorize via `pr-feedback/SKILL.md` (`COMMENT`, `CONFIRMED` only).
2. **Understand** — diff-first on ACs/contracts/guarantees; `context-routing.md` on demand. Reuse receipts (`static-analysis.md`): `--expected-scope` before `verify-check`. Skip unrelated `PREEXISTING_BASELINE`.
3. **Review coverage (`review-quality.md` §1–§4)** — cover all applicable perspectives `A..E` & `required_behavioral_dims` (`VERIFIED|INSPECTED|N_A(<reason>)|UNVERIFIED`) in parallel `SHARED_READ_ONLY` when risk/breadth warrants (keep discovery independent). Continue past 1st blocker; sweep siblings & unchanged callers; validate high-impact `SPECULATIVE` hypotheses if inexpensive. For MEDIUM+ or material contract/state/trust/integration changes, challenge the strongest plausible counterexample in P2/P3 per review-quality §2, within this pass.
   - **P1 Scope & tooling:** delta scope, `static-analysis.md` digest, mechanical/symbol signals, truncated=`INCOMPLETE`.
   - **P2 Correctness & removed lines:** ACs, domain/state/recovery logic, removed-line invariants, AI-debt signals.
   - **P3 Blast radius & perf:** 1 safety fact/boundary + non-grep downstream trace; perf (`CONFIRMED`/`EVIDENCED RISK`/`SPECULATIVE`).
   - **P4 Outside-diff:** cite artifact for reimpl/wrong-home/dup; keep guards unless unreachability proven.
   - **P5 Tests & residue:** 5Q test gate (`review-quality.md` §1) + [`references/residue-checklist.md`](references/residue-checklist.md) (**Delete → Simplify → Optimize**; arch→`b3-architecture-reviewer`).
4. **Follow-up, dedup & render** — on follow-up reviews, revalidate prior items (`RESOLVED|UNRESOLVED|NEW`; widen if systemic). Dedup by invariant/root cause (keep locations) via [`references/review-template.md`](references/review-template.md).
5. **Evidence & stop** — report exits, behavioral coverage, gaps (`UNKNOWN / INCOMPLETE`; when `review.bugbot=required` on delivery readiness, standalone review stays read-only and reports `UNKNOWN / INCOMPLETE` without fresh full-target Bugbot evidence), and `SPECULATIVE` separately. Stop after 1 pass.
