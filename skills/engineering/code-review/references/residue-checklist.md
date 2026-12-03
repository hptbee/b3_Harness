# Simplification, overengineering & implementation residue checklist

Reference for [`../SKILL.md`](../SKILL.md) (local-diff simplification/residue; system-shape architecture belongs to `simplest-correct` / `b3-architecture-reviewer`). Offload duplicates, complexity, and `L1`–`L4` dead-code/unused-dep scans to project-native tools + `b3 guard mechanical-check`/`symbol-check` first per [`../../../../workflows/references/static-analysis.md`](../../../../workflows/references/static-analysis.md):
- `exit 2` (`MECHANICAL_FINDINGS`/`SYMBOL_FINDINGS` `dangling_refs`) blocks unless proven textual FP; `exit 0` (`MECHANICAL_ADVISORY` `advisory_hits=` / `SYMBOL_ADVISORY` `orphan_internal`) is non-blocking and triaged with native lint + prod-caller checks.
- Ask: *“Given final implementation and current requirements, is all of this code still necessary?”* and *“Could the same requirements hold with less implementation and maintenance complexity?”*

## Implementation residue (risk-based)

- Duplicated business logic, state, derived state, validation, mappings, conditions, or configuration
- Unreachable paths, obsolete fallback behavior, or stale compatibility shims
- Dead feature flags, leftover migration logic, or temporary workarounds turned permanent
- Unnecessary defensive layers, wrappers, React effects, or duplicate subscriptions
- Pass-through wrappers or abstractions whose original consumer disappeared
- Obsolete overloads, stale DTO/model fields, duplicated API contracts, or obsolete cache layers
- Defensive guards for states proven impossible or irrelevant by current contracts
- Complexity or residue introduced by previous fix iterations (superseded guards, layered workarounds)
- Comments describing removed behavior, completed TODOs, or obsolete tests for removed behavior
- Old code paths retained after a replacement became canonical

## Disproportionate complexity (overengineering)

- Custom parsers, wrappers, or subsystems when simpler supported alternatives exist
- Speculative abstractions (1-adapter seams) or unmeasured optimizations/caches without bottleneck evidence
- Excessive validation or schema machinery for low-risk convenience features
- Reimplementation of standard library or native platform/tool functionality
- Unnecessary configuration layers or indirection for simple options
- Implementation and test scaffolding disproportionate to actual requirements (render-only padding, mock-echo, test-only hooks)

## Classification & Fix Order

| Class | Meaning | Action |
| --- | --- | --- |
| **CONFIRMED** (`CONFIRMED REDUNDANCY` / evidenced `CONFIRMED` overengineering) | Repo evidence proves no remaining responsibility, full duplication, or a concrete simpler alternative meeting all criteria below (never LOC alone) | Map to `simplification` + `CONFIRMED`; fix via **Delete → Simplify → Optimize** |
| **SPECULATIVE** (`LIKELY REDUNDANT`) | Strong signal, but a dependency, requirement, or simpler alternative remains unproven | Keep `SPECULATIVE` / non-blocking; do not delete without proof |
| **INTENTIONAL COMPLEXITY** | Concrete requirement holds (security, correctness, portability, compatibility, explicit spec, verified perf, external consumer) | Accept / preserve; do not flag or simplify away |
| **UNKNOWN** | Insufficient evidence to judge safety | Do not convert uncertainty into deletion |

Require a concrete simpler alternative meeting ALL security, correctness, portability, compatibility, and verified performance requirements—and **production-consumer verification** (`unit tests != runtime/production caller`, checking runtime entrypoints separately from tests) for unused/orphan symbols—before classifying overengineering or dead code as `CONFIRMED`. Fix confirmed overengineering using **Delete → Simplify → Optimize** (remove dead/redundant code first, simplify remaining logic/layers, optimize only with bottleneck evidence); never sacrifice correctness or security for lower LOC, never flag on line count alone, and never perform aesthetic line-count golf or unrelated refactors.

## Review passes: invariants, outside-diff & test/scaffolding gates

- **Removed-line invariant check:** for every deleted or modified line, name the invariant it enforced and confirm the replacement preserves it.
- **Blast-radius ("1 safety fact") & non-grep trace:** identify one safety invariant per changed boundary and trace downstream non-grep edges (wire schemas, DB columns/migrations, feature flags, config keys, async queues).
- **Ignorance vs Paranoia (outside-diff):**
  - *Ignorance:* flag reimplemented helpers, wrong module home, or duplicate rules **only** with a concrete artifact citation (`file:line` / symbol).
  - *Paranoia:* keep defensive null/bounds/retry guards unless unreachability or failure tolerance is proven by caller/type contracts.
- **AI-debt signals:** empty/swallowed `catch` blocks, missing `finally`/cleanup on acquired resources, and calls or packages absent from lockfile/types.
- **5-question test & scaffolding gate:** (1) Would a test fail if the defect returned? (2) Are expectations independent literals (not mirrored prod helpers or mock-echo)? (3) Are failure/edge paths covered for the risk? (4) Any test-only prod seams (`destroy()`/`resetForTest()`) or render-only padding? (5) Any leftover scratch scaffolding, debug flags, or unrequested dual-path shims?
