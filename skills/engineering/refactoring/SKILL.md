---
name: refactoring
description: "Use for behavior-preserving structure changes: extract, rename, split modules, dedupe. Not for features, behavioral bugfixes, or timing-changing perf work."
---

# Refactoring

Behavior-preserving change. If behavior should change, it is not this skill.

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

1. **Characterize current behavior** (tests, probes, or explicit INCOMPLETE).
2. **Prove redundancy & trace consumers** before deletion (do not spot complexity → delete aggressively): run `b3 guard symbol-check` + native dead-code/lint checks per `workflows/references/static-analysis.md` §3 (`L1`–`L4` + beyond-grep consumer check across dynamic imports/config/wire/DB, `unit tests != runtime/production caller`).
3. **Subtract-before-add & same-wave migration:** prune dead/duplicate paths before adding replacements; migrate all callers in the same wave and delete the old API immediately (no unrequested dual-path shims). If a staged deprecation window is explicitly scoped, add a top-of-file greppable quarantine/ceiling marker (`// DEPRECATED:` or `// SIMPLIFIED:`). Run scoped safe deterministic auto-fixes (formatting, unused imports) only inside writable owned `allowed-paths`, never silence warnings via suppressions without rationale, and run before final verification (`VERIFY_STALE`).
4. **Do not** mix feature work, dependency upgrades, or formatting-only dumps.
5. **Keep public contracts** unless the user expanded scope.
6. **Re-run** the characterization checks (`verification`).

## Progressive disclosure

- `L4` unused-dependency pruning & dependency hygiene: [`references/dependency-hygiene.md`](references/dependency-hygiene.md)
- Static analysis & `L1`–`L4` checks: `workflows/references/static-analysis.md`

## Verification

Refactor is done when the same checks still pass (or INCOMPLETE if they could not run). Silent “looks equivalent” is not enough.

## Failure handling

- No tests and cannot characterize → INCOMPLETE; do not large-rewrite
- Behavior accidentally changed → treat as bug; `debugging`

## Provenance

B3 engineering principles (smallest change). Superpowers TDD refactor step observed, not copied.
