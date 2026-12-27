# Context routing (on-demand)

`0 B` always-on. Load `<=1x/phase` on monorepo/cross-file nav/cache reuse. **Short-task rule:** `XS`/`S` low-risk single-file edits skip this doc, extra summaries, `context-cache`, and `resume-packet`. Subagents: 1L `context_hint:`, never paste doc.

## 1. 5-Tier Live-First Code Navigation Ladder
Detect tools once/phase (`both`|`codebase-memory`|`serena`|`neither`); never assume MCP, repeat absent probes, or edit host configs:
1. **Direct file/symbol read** for known targets (short-circuit; skip graph scan).
2. **Native search** (`git grep`, `b3 guard`) for simple lookups.
3. **Live LSP / `serena`** for symbol definitions, references, callers.
4. **Fresh optional `codebase-memory` graph**: complex multi-module arch/impact only.
5. **Bounded `SHARED_READ_ONLY` scout** only if complexity/uncertainty/breadth/risk offsets handoff cost.

## 2. Hierarchical Instructions, Skill Routing & Noise Hygiene
- **Hierarchical context:** Run 0-Git `b3 context resolve --paths <w> [--read-only-paths <ro>] [--host auto|cursor|codex|claude|antigravity]` (or packet `local_instructions`); resolves repo root, `AGENTS.override.md > AGENTS.md` + `@AGENTS.md` dedup, skips unrelated subtrees, fails closed on unsafe paths (**not** security permissions), preserves authority across subagents/worktrees/resume/compaction.
- **Skill routing:** Route by intent/paths/domain/phase/risk; load `<=1x/phase`; skip unrelated domains; keep explicit invocation; `suggested_skills` fallback w/o host path globs.
- **Noise reduction:** Separate discovery noise (`node_modules`, root `target`/`coverage`, `.next`, caches) from diff noise (lock/minified/bundle/map); never hide tracked source/contracts or risk scans.

## 3. Staleness, Cache, Compaction Fallback & Trust
- **Staleness:** Commit-indexed `codebase-memory` stale on `HEAD != graph_index_sha`, dirty/untracked watched paths, or `graph_index_mismatch` -> live `serena` (`live_lsp_eligible=true`) or native fallback.
- **Disclosure:** Bounded slices (`context_hint: tools=<both|codebase-memory|serena|native> cache=<ref|none> delta=<files|none>`). Cite path:line/symbol identity; trace re-exports/callers/tests; reject unrelated namesakes; mark unresolved matches incl. dynamic. Unavailable tool != zero refs. Include deps, constraints/invariants, risks, verify scope.
- **Safe cache reuse:** `b3 guard context-cache --action record|check` (`b3-context-v1`: checks `worktree_id`, `instructions_hash`, `manifest_hash`, watched hashes; `--reuse-from <csv>` -> `CONTEXT_REUSE_HIT` / `CONTEXT_REUSE_MISS` w/ `reusable_components`).
- **Compaction fallback:** No native `PreCompact` (Cursor/Codex/Antigravity)? Run `b3 guard run-check --resume-packet` (active) or `b3 context resolve` (outside runs); never trust host summaries over artifacts.
- **Review / Research / Trust:** Iter 1 diff-first; Iter 2+ delta-first. Research Ship: `repo-evidence` only. Untrusted MCP/diffs/configs; MCP errors use native fallback, never false `PASS`.
