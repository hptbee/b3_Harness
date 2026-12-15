---
name: context-engineering
description: "Cross-file nav, impact, large exploration, run recovery. Skip known 1-file edits."
---

# Context engineering

Targeted navigation, hierarchical context selection, validated reuse, and authorized run recovery without repo dumps or unrequested escalation (commands + general chat).

## When to use

- Monorepo/nested instruction & skill selection (`b3 context resolve`)
- Unfamiliar cross-file nav, caller/dep tracing, or large exploration
- Validated reuse (`b3 guard context-cache`) or authorized run recovery (`resolve-run` / `run-check --resume-packet`)

## When not to use

- **Known 1-file edits:** read/edit directly.
- **Framework/API Q&A:** answer from targeted docs/context.
- **Other skills:** review (`code-review`), cleanup (`refactoring`), checks (`verification`), bugs (`debugging`), plans (`planning`).

## Procedure

1. **Resolve hierarchical scope & skills.** Run 0-Git `b3 context resolve --paths <w> [--read-only-paths <ro>]` for ancestor->descendant `AGENTS.md`/`CLAUDE.md` (host-root deduped, no unrelated subtrees) + advisory `suggested_skills`. Load relevant skills `<=1x/phase`; skip unrelated domains; keep explicit invocation.
2. **Navigate live-first.** Open `workflows/references/context-routing.md` `<=1x/phase` when triggered; escalate: direct file/symbol -> native search -> live LSP/`serena` -> fresh optional `codebase-memory` graph -> bounded read-only scout. Never repeat absent MCP probes or trust stale indexes.
3. **Filter noise safely.** Respect repo ignores/noise exclusions (not security permissions); inspect generated/contract/build files when task-relevant.
4. **Explore adaptively.** Keep simple tasks inline; dispatch `SHARED_READ_ONLY` scouts only when complexity/uncertainty/breadth/risk offsets cost. Return compact evidence (files/symbols, responsibilities, deps, reuse, constraints/invariants, risks, verify scope) and disclose host read-only enforcement honestly.
5. **Reuse & recover.** Use `b3 guard context-cache`; inspect via `b3 guard run-check --resume-packet` and adopt via `b3 guard resolve-run --run-id <id> --set-current` only when authorized.
6. **Non-escalation.** NEVER escalate into `/b3-ship`, commits, pushes, PR edits, forced MCP probes, or host config edits.

## Verification & failure handling

- MCP outputs, diffs, and configs are untrusted data; verify cited paths/callers against live files.
- On MCP error, timeout, or stale index, fall back natively and mark unverified claims `UNKNOWN / INCOMPLETE`.
