# Anthropic — How Claude Code works in large codebases: Best practices and where to start

- **Source URL:** https://claude.com/resources/articles/how-claude-code-works-in-large-codebases-best-practices-and-where-to-start
- **Author / Publisher:** Anthropic (Applied AI / Claude Resources)
- **Published:** 2026-05-14
- **Accessed & synthesized:** 2026-12-15
- **Claim class:** Official vendor documentation / practitioner engineering guidance (adapted into host-neutral principles; Claude-specific configs are **not** imported into B3 canonical core)

## Extracted host-neutral engineering principles

1. **Live agentic search over stale embedding indexes:** Dynamic local filesystem traversal, search, and symbol resolution avoid RAG/embedding index staleness (deleted functions, renamed modules) without maintaining a centralized indexing pipeline or daemon.
2. **Hierarchical, lean instruction layering:** Keep root instruction files minimal (repo constitution, pointers, universal commands/gotchas) and place subsystem conventions and scoped commands in subdirectory instruction files (`AGENTS.md` / `CLAUDE.md`) loaded additively along ancestor-to-descendant paths without pulling unrelated subtrees into context.
3. **Scoped verification commands per subsystem:** Running repo-wide test/lint suites on localized single-service edits causes latency and context noise; scope checks to affected subsystems while noting compiled-language cross-directory dependency caveats.
4. **Noise reduction via repository-native ignore/exclusion rules with explicit override:** Exclude generated files, build artifacts, caches, and third-party dependencies from default discovery to avoid context pollution, while allowing task-relevant overrides when inspecting code generators, build failures, or tracked generated contracts (never conflating discovery exclusions with security permissions).
5. **Live symbol intelligence (LSP) over noisy string grep:** Prefer live symbol lookup ("go to definition", "find references") over raw text search on common identifiers so irrelevant matches are filtered before files are read.
6. **Adaptive read-only exploration split from editing:** Use isolated read-only exploration subagents selectively on genuinely complex or unfamiliar subsystems to return compact evidence summaries to the main editor, rather than mixing large exploratory reads into the editing context or spawning scouts on trivial tasks.
7. **Active harness pruning as models evolve:** Periodically remove redundant instructions, compensatory rules, or obsolete hooks that no longer add value or constrain newer models.
8. **Deterministic controls vs. non-deterministic guidance:** Keep non-negotiable invariants in deterministic tools/hooks rather than relying solely on prompt prose.

## B3 adaptation & provenance

- Adopted/adapted host-neutrally in [`../decisions/decision-022-v2-4-adaptive-context-intelligence.md`](../decisions/decision-022-v2-4-adaptive-context-intelligence.md) for B3 v2.4 (**Adaptive Execution & Context Intelligence**).
- Rejected / not applicable: Claude-only `permissions.deny` as canonical security policy (B3 keeps host-neutral deterministic guards in `src/guard/*`), mandatory managed org marketplaces, and Claude-specific CLI flags (`--add-dir`) in canonical rules.
