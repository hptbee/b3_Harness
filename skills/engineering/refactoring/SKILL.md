---
name: refactoring
description: "Behavior-preserving structure edits: extract, rename, split, dedupe. Not for features, bugfixes, or timing-changing perf."
---

# Refactoring

Behavior-preserving change. Use this method for structural edits and confirmed residue removal.

## When to use

- Unwieldy file, duplicated logic, unclear names
- Safely removing confirmed implementation residue or semantic redundancy identified in review
- Preparing a seam for a later feature
- User asks to clean up without new features

## When not to use

- New product behavior → `problem-solving`
- “Make it faster” → performance skills
- Review-only → `code-review`
- Unconfirmed redundancy (LIKELY REDUNDANT or UNKNOWN) without evidence → investigate before editing
- Deleting intentional complexity (compatibility, security boundaries, error fallbacks)

Near miss: “refactor and add validation” is two jobs — split; validation is behavior.

## Procedure

1. **Characterize current behavior.** Reuse valid behavioral checks and record the contracts they cover. Run missing probes before edits.
2. **Use native evidence first.** Discover project-native analysis once per scope using `workflows/references/static-analysis.md`. Reuse compatible compiler, lint, symbol and dependency results. Run targeted native checks for missing evidence, then `b3 guard symbol-check` or semantic tracing for unresolved symbol or consumer coverage. Keep native advisories distinct from proof of redundancy.
3. **Prove production-consumer closure before deleting.** Check callers, runtime entrypoints, dynamic imports/references, config, wire or DB contracts, adapters and external/public API use separately from tests. Remove confirmed redundancy only. Preserve intentional complexity and leave uncertain candidates in place.
4. **Make the scoped change.** Subtract before adding replacements, migrate all affected callers/consumers atomically in the same change, and remove the obsolete API/code unless a staged deprecation was explicitly requested. Preserve public contracts unless scope explicitly expands. Apply authorized deterministic fixes only inside owned paths per static-analysis guidance.
5. **Verify behavior preservation & commit.** Inspect the cumulative owned diff against preserved contracts and invariants (never self-certify review or nest Ship), use `verification` for the current tree, reuse fresh scoped proof, and rerun before/after characterization (positive + negative controls and unchanged consumers) affected by the change to prove behavioral equivalence. Commit each logical, independently verifiable, risk-reviewed unit at the earliest safe opportunity under single-writer ownership (never commit while shared-worktree peers write; no arbitrary quotas, forced fragmentation, or auto-push/merge). Keep features, dependency upgrades, and formatting churn out of the change.

## Progressive disclosure

- `L4` unused-dependency pruning & dependency hygiene: [`references/dependency-hygiene.md`](references/dependency-hygiene.md)
- Static analysis & `L1`–`L4` checks: `workflows/references/static-analysis.md`
- Context routing (on demand): `workflows/references/context-routing.md` (unfamiliar callers/impact; skip known 1-file edits, never escalate into `/b3-ship`, pushes, PR edits, or host config edits).

## Verification

Behavior preservation requires executed or validated fresh evidence. Return INCOMPLETE when characterization or verification is missing.

## Failure handling

- No tests and cannot characterize → INCOMPLETE; do not large-rewrite
- Behavior accidentally changed → treat as bug; `debugging`

## Provenance

B3 engineering principles (smallest change). Superpowers TDD refactor step observed, not copied.
