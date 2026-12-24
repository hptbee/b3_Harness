# Clarification Gate & Global Planning Contract (On-Demand)

Canonical clarification contract anchored by `rules/engineering-principles.md` (Rule 1), inherited proportionally via [`dispatch-naming.md`](dispatch-naming.md). Loaded **on demand** when complexity or material ambiguity warrants—never into worker briefs or routine `XS`/`S` tasks.

## Configuration & Field-Level Precedence

```toml
[planning]
clarification_gate = true
understanding_threshold = 96   # integer 1..=100
```

- **Defaults & precedence:** `per-invocation --override > env vars (B3_CLARIFICATION_GATE, B3_UNDERSTANDING_THRESHOLD) > <project>/.b3/config.toml > ~/.b3/config.toml (B3_CONFIG_PERSONAL) > built-in defaults (true, 96)`.
- **Resolve once & per-field fallback:** Parent resolves `[planning]` **once per invocation** without mutating config/host files; missing or invalid fields fall back **per field to the next valid layer**, then defaults (never blocks on bad config).

## Risk-Based Proportionality & Assessment

Pair task size (`XS` | `S` | `M` | `L` | `XL` | `XXL`) with risk (`LOW` | `MEDIUM` | `HIGH` | `CRITICAL`)—size never replaces risk (a small authz edit needs deeper review than a large refactor):

- **`XS` / `S` (clear, localized, low-risk):** Confirm intent, inspect targets, execute immediately; skip full rubric, numeric scorecards, and extra artifacts.
- **`M` / `L` (multi-file / moderate):** Define goal, requirements, constraints/non-goals, `AC1..ACn`; inspect code/docs/configs/tests/`research/decisions/`; assess relevant dimensions.
- **`XL` / `XXL` or `HIGH` / `CRITICAL` risk:** Assess shared contracts, deps, compatibility, security/authz/privacy, external side effects, irreversible choices; isolate uncertain slices and continue safe work.

**7-Step Contract:** (1) Core objective, (2) Explicit reqs, (3) Constraints & non-goals, (4) Testable `AC1..ACn` & verification, (5) Project context discovery, (6) Local uncertainty resolution, (7) Material ambiguity gate.

**10 Dimensions:** (1) Intent, (2) Functional/edge cases, (3) Scope/non-goals, (4) Deliverables/targets, (5) ACs/verification, (6) Tech/arch constraints, (7) Compatibility/boundaries, (8) Security/authn/authz/privacy, (9) External side effects, (10) Irreversible/destructive choices.

## Non-Blocking Gate Behavior

Treat `understanding_threshold` (`96`) as an **evidence-grounded heuristic trigger**, not rigid math. **Never** inflate scores, and **never** block solely on score `< understanding_threshold` when zero actionable material ambiguity remains.

1. **Repo-first recon & assumption triage:** Inspect existing code, configs, tests, contracts, and decisions before asking. Never invent domain rules, silently pick contradiction winners, or replace requirements with implementation assumptions. Sort minor/reversible builder defaults into labeled **`Assumptions`** vs material user-decision blockers; separate **deferrable unknowns** (isolated/non-blocking) from **blocking ambiguity** (halts affected slice).
2. **Clear & zero material ambiguity:** Proceed autonomously—no scorecards, no re-asking answered questions, and no confirming routine conventions.
3. **Understanding `< understanding_threshold`:** Resolve routine gaps via repo conventions and reversible `Assumptions`; ask **only** when material ambiguity needs a user decision.
4. **Material ambiguity remains (`<= 5` batched questions):** Hold **only** affected tasks (zero speculative edits), rank questions by `Impact * Uncertainty` (`scope/security > data/UX > technical`, capped at **`<= 5`** per batch: unclear point, impact, options + tradeoffs, recommended default), and continue independent/deferrable work.
5. **Critical, irreversible, security, or authz ambiguity:** Block affected work **regardless of score** (never average away critical unknowns).
6. **Disabled (`clarification_gate = false`):** Use reversible repo-consistent assumptions for routine gaps and document material assumptions. **Never** bypass security/authz, user authorization, research/Owner governance ([`../research-ship.md`](../research-ship.md)), `--protected-paths`, destructive safeguards, or `merge-policy-check` (`BLOCKED` if mandatory auth or required decision is missing or unverified).

## Parent-Only Ownership & Maximum Safe Parallelism

- **Parent (sole clarification owner):** Resolves `planning:` once, assesses scope, owns user questions, merges worker uncertainties, updates plan/deps, releases unblocked tasks immediately, and reassesses only affected slices.
- **Scouts & Reviewers:** Inspect context and report gaps, risks, contradictions, and evidence to Parent without restarting clarification.
- **Implementation workers:** Execute `Context Packet`, report new material ambiguity to Parent, continue unaffected work. Workers **must NOT** load `clarification-gate.md`, re-read `config.toml`, recalc percentages, ask users, or restart planning.
- **Continuous isolation (`A..F`):** Hold `A` and `depends_on: [A]` (`B, C, D`) while running independent `E`/`F`; release eligible dependents immediately once `A` is clarified & verified per [`dispatch-naming.md`](dispatch-naming.md).

## Targeted Reassessment & Inheritance

Never re-run clarification on routine steps. Reassess **only** on material triggers (new req, contradicting evidence, major scope shift, unknown arch constraint, untestable AC, new irreversible/security choice); invalidate **only** affected slices; keep valid work and receipts.

Inherited proportionally across all 14 commands (see [`dispatch-naming.md`](dispatch-naming.md)).
