---
name: b3-implement
description: "Execute a specified change or plan via the default engineering loop (guards, tests, review). Not for plan-only or full lifecycle delivery."
---

# b3-implement

Resolve `B3_HOME` (env, `.b3/home`, host fallback, or this repo). Execute one authorized change or supplied plan using `{B3_HOME}/skills/engineering/problem-solving/SKILL.md` directly. This single-hop command skips `workflows/feature-implementation.md` for routine work.

Reuse current specs, plans, contracts, and fresh receipts. For non-fast-path multi-file changes, run `b3 context resolve` once to surface local instructions and domain skills; use the smallest relevant domain skill when needed. The problem-solving skill owns adaptive test-first, incremental verify, pre-review implementation convergence, and the verification/review gates. Choose the tools and investigation order that establish the change's scope and prove the result. Apply `{B3_HOME}/workflows/references/dispatch-naming.md` when routing or partitioning work, honoring `--inherit`.

Report the change, executed evidence, review outcome, and any unresolved blockers. Stop after this request's bounded verification and review. Run `/b3-review-loop` or `/b3-ship` only when explicitly requested.
