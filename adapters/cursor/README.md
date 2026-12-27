# Cursor adapter

B3 keeps canonical rules, skills, commands, and agents in host-neutral root directories (`rules/`, `skills/`, `commands/`, `agents/`). Cursor can consume that single source of truth **globally (once per machine under `~/.cursor/`)** without touching unrelated repos, **per-repo via `b3 install product`**, or inside this B3 checkout via `b3 sync`.

> **Native binary:** If the pinned release has a matching asset or verified offline bundle, obtain `b3` via [`../../scripts/bootstrap-b3.ps1`](../../scripts/bootstrap-b3.ps1) / [`../../scripts/bootstrap-b3.sh`](../../scripts/bootstrap-b3.sh) (zero-Rust checksum-verified bootstrapper); otherwise build from a fresh isolated checkout of the pinned tag with `cargo build --release --locked`. See [release availability](../README.md).

## 1. Global installation (recommended, one-time per machine)

Installs under `~/.cursor/` via `b3 install cursor` (idempotent, dry-run safe, manifest-tracked `.b3-global-manifest`):
- **Skills (`~/.cursor/skills/<skill-name>`):** 1-level flattened junctions/symlinks to canonical `skills/*` (supports both Cursor IDE and Cursor CLI; excludes `adapters/command-skills/` to avoid duplicate `/` entries).
- **Commands (`~/.cursor/commands/b3-*.md`):** 14 thin generated entrypoints (`/b3-plan`, `/b3-implement`, `/b3-debug`, `/b3-research`, `/b3-audit`, `/b3-review`, `/b3-refactor`, `/b3-verify`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, `/b3-pr-resolve`, `/b3-pr-reply`, `/b3-pr-comment`) resolving `B3_HOME` globally via `~/.cursor/b3-home`.
- **Subagents (`~/.cursor/agents/b3-*.md`):** 6 generated role definitions (`b3-planner`, `b3-reviewer`, `b3-fixer`, `b3-security-reviewer`, `b3-architecture-reviewer`, `b3-performance-reviewer`) keeping `model: inherit` by default, or materializing resolved `model:` from personal `~/.b3/config.toml` (`[models.hosts.cursor]` / `[models.tiers]`) for `fixed` or single-model `adaptive` roles (see Section 4).
- **Global Rules fallback (`~/.cursor/b3-user-rules.txt`):** compact plain-text baseline (`<= 1,200 B`) for **Cursor Settings > Rules > User Rules** (manual paste required — Cursor has no documented `~/.cursor/rules/*.mdc` directory).

### One-command CLI (`install`, `verify`, `update`, `uninstall`)

```bash
b3 install cursor
b3 install cursor verify
b3 install cursor update
b3 install cursor uninstall
```

To manage Cursor together with Antigravity from one shared canonical `B3_HOME`, use the unified dispatcher:

```bash
b3 install global --action install --host cursor
b3 install global --action install --host all
b3 install global --action verify --host all
```

Supports `--cursor-home <dir>`, `--plugin-root <dir>` / `--antigravity-plugin-root <dir>`, `--b3-home <dir>`, and `--user-home <dir>`. See [`../antigravity/README.md`](../antigravity/README.md) for Antigravity checks.

**Optional configuration & model preferences:** `b3 install global` initializes `~/.b3/config.toml` (`B3_CONFIG_PERSONAL`; skipped with `B3_SKIP_CONFIG_INIT=1`) after a successful install/update without overwriting existing preferences. If you use `b3 install cursor` directly, run `b3 config init` or copy [`../../config/config.example.toml`](../../config/config.example.toml) to `~/.b3/config.toml`. Manage settings with `b3 config <show|get|set|validate|init>`; personal `[models.hosts.cursor]` / `[models.tiers]` are materialized into `~/.cursor/agents/*.md` on `install`/`update` for `fixed` or single-model `adaptive` roles (other preferences stay advisory via `b3 config get --route`; see Section 4 and [`../../docs/configuration.md`](../../docs/configuration.md)).

- Pass `--dry-run` to preview changes without touching disk.
- Pass `--force` to replace conflicting same-named unmanaged files. Unrelated user files (`~/.cursor/skills/my-*`, custom commands/agents) are never removed or modified.

### Arbitrary-project usage examples

In any Git repo that has never run `b3 install product`:
- Type `/b3-plan`, `/b3-research`, `/b3-audit`, `/b3-review`, `/b3-refactor`, `/b3-verify`, `/b3-debug`, `/b3-implement`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, `/b3-pr-resolve`, `/b3-pr-reply`, or `/b3-pr-comment`.
- Let B3 resolve `B3_HOME` in order: `B3_HOME` env -> project `.b3/home` -> `~/.cursor/b3-home`.
- **Host-native parallel/subagent fallback:** When Cursor subagent isolation or parallel dispatch is unavailable, workflows degrade cleanly to `SEQUENTIAL` (`no_host_isolation` / `sequential_host_fallback` per [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md)) and record `SINGLE_AGENT_LIMIT` / `UNKNOWN` where independent review is required.

## 2. Global vs. project-specific overrides

- **Project overrides win on project requirements:** repo `AGENTS.md`, `.cursor/rules/*.mdc`, `.cursor/skills/`, `.cursor/commands/`, and `.cursor/agents/` extend or override global B3 defaults.
- **`b3 install product` is optional:** only needed when a team wants repo-committed `.b3/home` and `.cursor/commands/*.md` shared via Git.
- **Per-project coexistence:** project `.cursor/commands/b3-*.md` and `.b3/home` from `b3 install product` remain compatible alongside global `~/.cursor/`.

## 3. Alternative local/product modes

| Mode | Command | When |
| --- | --- | --- |
| Inside this B3 checkout | `b3 sync --host cursor` | Generates gitignored `.cursor/{skills,commands,agents}` links + `.cursor/rules/*.mdc` wrappers (`alwaysApply: true` for hard global rules, `false` for `simplest-correct`) without overwriting user `.mdc` files |
| Optional per-project attach | `b3 install product --product-root <dir> --host cursor` | Team-committed repo pointer |

Do **not** also activate `.agents/skills` or `.claude/skills` in the same checkout — Cursor cross-loads those roots (`b3 install` / `b3 sync` emits `COEXISTENCE_WARNING:` if overlapping `~/.agents/skills/` or `~/.claude/skills/` exist).

## 4. Known limitations & honest status

- **Global User Rules UI:** Cursor stores global User Rules in Cursor Settings (plain text); automatic script injection is not supported (`b3-user-rules.txt` must be pasted once manually).
- **Cursor CLI nesting:** Flattened 1-level skill links ensure compatibility with both Cursor IDE and CLI.
- **Filesystem vs. runtime verification:** Automated native Rust tests verify links, SHA-256 hashes, conflicts, updates, paths with spaces, and clean uninstall (`PASS`), **not** live Cursor UI/CLI discovery (`UNKNOWN / INCOMPLETE` until exercised in Cursor).
- **Model overrides:** Orchestrator stays the parent session ([`../../review-loop/models.md`](../../review-loop/models.md)), and committed `agents/*.md` keep `model: inherit`. When you configure `[models.hosts.cursor]` or `[models.tiers]` in personal `~/.b3/config.toml` ([`../../docs/configuration.md`](../../docs/configuration.md)), `b3 install cursor` / `b3 install cursor update` materializes the resolved `model:` into generated `~/.cursor/agents/*.md` (ignoring project config and env overrides) for `routing = "fixed"` or single-model `adaptive` roles, while keeping `model: inherit` for `routing = "native"`, `"auto"`, and multi-model `adaptive` roles (until host runtime override precedence is verified). Re-run `b3 install cursor update` after changing `[models]` in `config.toml`. After changing `model:`, start a new Agent chat and run `/b3-review-loop` to verify the parent dispatches isolated agents instead of running in one turn (subagent auto-delegation remains **NOT VERIFIED** as a product-wide claim per [`../../research/validation/cursor-host-v3.md`](../../research/validation/cursor-host-v3.md)).

## 5. Runtime smoke-test checklist (2 unrelated Cursor projects)

Run this manual check on two local Git repos (`repo-a`, `repo-b`) that have **never** run `b3 install product`:
1. Paste `~/.cursor/b3-user-rules.txt` into **Cursor Settings > Rules > User Rules**.
2. **Commands (`/b3-plan`, `/b3-verify`):** in `repo-a` and `repo-b`, confirm `/` shows all 14 B3 commands (`/b3-plan`, `/b3-implement`, `/b3-debug`, `/b3-research`, `/b3-audit`, `/b3-review`, `/b3-refactor`, `/b3-verify`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, `/b3-pr-resolve`, `/b3-pr-reply`, `/b3-pr-comment`), and resolves `B3_HOME` via `~/.cursor/b3-home` without creating `.b3/home` in the repo.
3. **Skills:** verify skill triggers (e.g., review/debugging) load from `~/.cursor/skills/<name>/SKILL.md` cleanly.
4. **Rules precedence:** add a temporary project rule in `repo-a/.cursor/rules/` or `repo-a/AGENTS.md` and confirm Cursor honors the project rule over personal defaults.
5. **Subagents:** invoke an independent review (`b3-reviewer` / `b3-security-reviewer`) and confirm isolated read-only findings return cleanly (or record `UNKNOWN / INCOMPLETE` / `SINGLE_AGENT_LIMIT` per [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md) if the host cannot isolate subagents).
6. Confirm `git status` in both repos has zero unexpected B3 files when finished.

## 6. Optional Bugbot integration & personal rule migration

B3 defaults to `[review] bugbot = "off"` (zero Bugbot probing, dispatch, or budget use). When enabling `[review] bugbot = "auto"` (graceful fallback when unavailable) or `"required"` (mandatory gate; see [`../../review-loop/convergence.md`](../../review-loop/convergence.md) §5):

- **Prevent double dispatch (personal Cursor rule migration):** Keep personal global settings intact on disk. Standalone personal Bugbot rules must **remain active** outside B3 workflows, when `review.bugbot = "off"`, or when an unrelated/stale/already-completed ledger exists — **never** suppress standalone Bugbot merely because a ledger file exists. Defer standalone Bugbot to the B3 parent orchestrator **only when all four hold**:
  1. An active B3 review/delivery workflow (`/b3-implement`, `/b3-review`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, or `/b3-pr-resolve` with code edits) is executing in the current session,
  2. Effective `review.bugbot` is `"auto"` or `"required"` (`b3 config get --key review.bugbot`; NOT `"off"`),
  3. The target under review matches the B3 workflow's active target snapshot, and
  4. The parent orchestrator confirmed ownership via atomic ledger reservation (`bugbot_decision=NEW|IN_FLIGHT|REUSED|BUDGET_EXHAUSTED`).
- **Separate ledger bookkeeping from native Bugbot invocation:**
  - *Bookkeeping (`b3 guard review-ledger`):* `--action update --ledger-path <path> --bugbot-status dispatched` atomically reserves execution (`NEW` permits native dispatch; `IN_FLIGHT` waits/reconciles without a second invocation; `REUSED` reuses validated evidence; `BUDGET_EXHAUSTED` blocks new dispatch and standalone fallback MUST NOT run to bypass it). Record results with `--bugbot-status completed|incomplete|failed --bugbot-dispatch-id <id>`. The CLI never invokes Cursor Bugbot itself.
  - *Native invocation:* ONLY when reservation returns `bugbot_decision=NEW` does the parent invoke native Cursor Bugbot (`SHARED_READ_ONLY` alongside `b3-reviewer`).
- **Native diff fidelity & target equivalence:** Native Cursor Bugbot (`Diff: "branch changes"`) inspects **committed + staged + unstaged** changes against merge-base (pass explicit `Base Branch` on non-default bases); dirty local fixes mask committed targets, so keep working-tree clean for `full_committed`, or commit before certifying committed delivery (`full_working_tree` with dirty/staged changes never certifies a defective committed `HEAD`, and any pre-commit Bugbot evidence becomes stale once a commit advances `HEAD` and must be reconciled on the clean committed `HEAD` in Finalize before delivery). Never stash or discard user files.
- **Copy-paste personal handoff rule:** Prefer adding the handoff clause directly to your existing personal Bugbot rule (zero extra always-on rule). If kept as a separate user-managed file (`.cursor/rules/b3-bugbot-handoff.mdc`, never written automatically by B3), set `alwaysApply: true` (or match your personal Bugbot rule's exact `globs`) so Cursor activates it whenever your personal Bugbot rule triggers:

```markdown
---
description: Coordinate Bugbot ownership with active B3 workflows without suppressing standalone runs
alwaysApply: true
---
Outside B3 workflows (`/b3-implement`, `/b3-review`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, `/b3-pr-resolve`), or when `review.bugbot` is `"off"`, or for unrelated/stale/completed runs, run your standalone Bugbot behavior normally — never skip Bugbot solely because a ledger file exists.
Inside an active B3 workflow on a compatible target with `review.bugbot` set to `"auto"` or `"required"`, do not auto-trigger a second standalone Bugbot pass or fall back to standalone Bugbot on `BUDGET_EXHAUSTED`: let the B3 parent reserve ownership via `b3 guard review-ledger --action update --ledger-path <path> --bugbot-status dispatched` and invoke native Bugbot at most once only when `bugbot_decision=NEW` (recording `completed|incomplete|failed` with `--bugbot-dispatch-id <id>`).
```

- **Boundary note:** B3 adds **no** Git hooks; manual `git push` or external UI triggers run outside B3-orchestrated workflows cannot be deduplicated by B3 instructions alone.

### Minimal Live Cursor Acceptance Procedure

Live Cursor Bugbot runtime is **`LIVE_CURSOR_NOT_VERIFIED`** (`NOT_VERIFIED`) until exercised on a Cursor host with Bugbot access. On a scratch branch in a test repo:
1. Set `[review] bugbot = "auto"` in `.b3/config.toml` and run `/b3-review` on a known branch diff (confirm single-pass read-only output, `bugbot_decision=NEW` on first dispatch, `IN_FLIGHT` if re-triggered mid-run, `bugbot_dispatches=1`, and inspected scope matches branch diff).
2. Make a surgical fix without amending unrelated commits, run `/b3-review-loop`, and confirm stale/late prior evidence (`bugbot_dispatch_id`) is rejected while fixed findings re-verify cleanly.
3. Run Finalize -> pre-push / PR (`merge-policy-check`) on an unchanged verified snapshot and confirm `bugbot_decision=REUSED` (`bugbot_reused=true`, `0` additional invocations, even at budget cap), while dirty `working_tree` evidence still blocks defective committed `HEAD` delivery and `BUDGET_EXHAUSTED` blocks new uncached dispatches.
4. Outside B3 or with `review.bugbot = "off"`, verify a personal standalone Bugbot rule still fires normally even when an old ledger exists.

## References

- [`../README.md`](../README.md)
- [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md)
- [`../../research/sources/cursor-docs-2026-09.md`](../../research/sources/cursor-docs-2026-09.md)
- [`../../research/decisions/decision-013-host-neutral-multi-host-layout.md`](../../research/decisions/decision-013-host-neutral-multi-host-layout.md)
- [`../../research/decisions/decision-017-global-cursor-integration.md`](../../research/decisions/decision-017-global-cursor-integration.md)
