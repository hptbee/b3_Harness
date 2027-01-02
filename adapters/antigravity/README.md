# Antigravity adapter

**Status:** implemented adapter; targeted in-workspace `/b3-ship` and subagent dispatch were observed in [`../../research/validation/antigravity-host-v1.md`](../../research/validation/antigravity-host-v1.md), while cross-project global plugin loading, `actual_model`, live IDE hooks, and billed token telemetry remain `UNKNOWN / INCOMPLETE`.

> **Native binary** — check [release availability](../README.md#release-availability) before installing. Use the verified installer for a published native target or [build from a fresh pinned checkout](../README.md#build-from-source-on-linux-and-macos) with `cargo build --release --locked`. Keep `B3_HOME` aligned with the binary.

## This repo → Antigravity

| Core | Antigravity mapping |
| --- | --- |
| `AGENTS.md` | Native workspace rule (auto-loaded from repo root) |
| `rules/*.md` | Referenced via `AGENTS.md` in-repo, or bundled into plugin `rules/AGENTS.md` (plain Markdown, no frontmatter, `< 24,000 B`, with global `B3_HOME` and project-precedence header) |
| `skills/` | Generated gitignored `.agents/skills.json` (`b3 sync --host antigravity`), flattened `.agents/skills/<name>` (`b3 install product --host antigravity`), or global `~/.gemini/config/skills.json` category entries + plugin `skills/<name>` links |
| `commands/` + `adapters/command-skills/` | Exposed as command skills (`b3-plan`, `b3-implement`, `b3-debug`, `b3-research`, `b3-audit`, `b3-review`, `b3-refactor`, `b3-verify`, `b3-review-loop`, `b3-ship`, `b3-research-ship`, `b3-pr-resolve`, `b3-pr-reply`, `b3-pr-comment`) inside `~/.gemini/config/skills.json`, plugin `skills/`, or `.agents/` |
| `agents/*.md` | Rendered into plugin `agents/<name>.md` (`subagent: true`, `mainAgent: false`, least-privilege `tools:`, with `model:` materialized from personal `~/.b3/config.toml` `[models.hosts.antigravity]` / `[models.tiers]` for `fixed` or single-model `adaptive` roles, or omitted for `native` / `"auto"` / multi-model `adaptive` roles), or dynamically delegated via `define_subagent` / `invoke_subagent` |

## Capability & Verification Matrix

| Antigravity Surface / Scenario | B3 Use | Tier |
| --- | --- | --- |
| Targeted in-workspace `/b3-ship` & subagent dispatch | Verified inside workspace checkout ([`../../research/validation/antigravity-host-v1.md`](../../research/validation/antigravity-host-v1.md)) | `VERIFIED` |
| Native adapter generation & verification (`b3 sync --host antigravity`, `b3 install product`, `b3 install antigravity`, `bootstrap-b3.sh`, `B3_STATE_DIR`) | File/link/manifest parity, SHA-256 verification, conflict guards, and clean uninstall via Rust integration tests | `VERIFIED` |
| **Antigravity Remote Agents** (Linux sandbox with pinned source build or staged bundle) | Ephemeral container install (`b3 install product --host antigravity` or `b3 install antigravity` when `~/.gemini/config` is writable) | `SUPPORTED BUT NOT LIVE-VERIFIED` |
| Cross-project global plugin loading (`~/.gemini/config/plugins/b3-harness/` + `skills.json`), `actual_model`, live IDE hooks (`b3 hook install`) | End-to-end activation across unrelated workspaces and IDE event-hook runtime | `SUPPORTED BUT NOT LIVE-VERIFIED` |
| Single-agent / read-only `~/.gemini/config` / offline sandbox fallback | Degrades to `SEQUENTIAL` (`no_host_isolation` / `sequential_host_fallback` + `SINGLE_AGENT_LIMIT`) or repo-local `.agents/skills/`; remote `b3 pr` stays `UNKNOWN / INCOMPLETE` | `DEGRADED` |
| Cross-target live bootstrap, `arm64` Linux prebuilts, `--separate-git-dir`, symlinked config/policy, stale sandbox path reuse | Fails closed (`--dry-run` only cross-target, `STATE_UNSAFE`, or `repo_common_dir` / `product_root` / `b3_home` mismatch on resume) | `UNSUPPORTED` |

*(MCP `mcp_config.json` remains host/user-managed outside `b3`.)*

## Subagent tool mapping

Canonical `agents/*.md` frontmatter maps to Antigravity subagent frontmatter (`subagent: true`, `mainAgent: false`, explicit `tools:`, with optional `model:` materialized only from personal `~/.b3/config.toml` for `fixed` or single-model `adaptive` roles — never hardcoded in canonical source):

| B3 role | Source `readonly` | Antigravity `tools` |
| --- | --- | --- |
| `b3-planner`, `b3-reviewer`, `b3-security-reviewer`, `b3-architecture-reviewer`, `b3-performance-reviewer` | `true` | `[read_file]` |
| `b3-fixer` | `false` | `[read_file, edit_file, write_file, run_command, manage_task]` |

## 1. Global installation (recommended, one-time per machine)

Generates and manages `~/.gemini/config/plugins/b3-harness/` and registers B3's real skill category directories plus `adapters/command-skills` in `~/.gemini/config/skills.json` from one canonical `B3_HOME` without copying framework prose or modifying unrelated projects. Works across all local repositories without running `b3 install product` (custom `entries`, `inherits`, and extra keys in `skills.json` are preserved on install, update, and uninstall).

### One-command CLI (`install`, `verify`, `update`, `uninstall`)

Use either the unified host dispatcher or the standalone Antigravity installer:

```bash
# Unified dispatcher (antigravity, cursor, or all)
b3 install global --action install --host antigravity
b3 install global --action install --host all

# Direct plugin manager (install, verify, update, uninstall)
b3 install antigravity
b3 install antigravity verify
b3 install antigravity update
b3 install antigravity uninstall
```

**Optional configuration & model preferences:** `b3 install global` initializes `~/.b3/config.toml` (`B3_CONFIG_PERSONAL`; skipped with `B3_SKIP_CONFIG_INIT=1`) on successful install/update and preserves it on later updates/uninstall without touching any existing user files. With `b3 install antigravity` directly, run `b3 config init` or copy [`../../config/config.example.toml`](../../config/config.example.toml) to `~/.b3/config.toml`. Manage settings with `b3 config <show|get|set|validate|init>`; personal `[models.hosts.antigravity]` / `[models.tiers]` are materialized into generated plugin `agents/*.md` on `install`/`update` for `fixed` or single-model `adaptive` roles (ignoring project config and env overrides), while `native`, `"auto"`, and multi-model `adaptive` roles omit static `model:` so task-specific `b3 config get --route` is preserved (re-run `b3 install antigravity update` after editing `[models]`; see [`../../docs/configuration.md`](../../docs/configuration.md)).

- Pass `--dry-run` to preview `install` or `uninstall` without modifying disk.
- Normal `install`/`update` checks SHA-256 values recorded in `.b3-plugin-manifest` **before writing**. Modified generated files cause `UPDATE_CONFLICT` and are preserved. Back up your edits before using `--force` to deliberately replace same-named generated files or skill directories.
- Untracked symlinks and custom agents are never pruned; an untracked symlink colliding with a desired B3 skill name must be moved manually, even with `--force`.
- Custom target/path flags (for sandboxes or non-default homes): `--plugin-root <dir>`, `--b3-home <dir>`, and `--user-home <dir>` (or `--antigravity-plugin-root <dir>` / `--plugin-root <dir>` and `--cursor-home <dir>` via `b3 install global`).
- `verify` checks each capability surface independently (`check.plugin`, `check.rules`, `check.skills`, `check.commands`, `check.agents`, `check.skills_json`), hashes `plugin.json`, `rules/AGENTS.md`, and `agents/*.md` against canonical `B3_HOME` to detect drift, validates `~/.gemini/config/skills.json` B3 entries plus Windows NTFS junctions / POSIX symlinks, and scans for duplicate roots (`COEXISTENCE_WARNING:`).

### Arbitrary-project usage examples

In any local repository that has never run `b3 install product`:
- Invoke `/b3-plan`, `/b3-implement`, `/b3-debug`, `/b3-research`, `/b3-audit`, `/b3-review`, `/b3-refactor`, `/b3-verify`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, `/b3-pr-resolve`, `/b3-pr-reply`, or `/b3-pr-comment` (or describe the workflow intent).
- Bundled `rules/AGENTS.md` supplies the global `B3_HOME` fallback when neither `B3_HOME` env nor product `.b3/home` exists, so canonical `workflows/ship.md`, `review-loop/strategy.md`, native `b3 guard` commands, and skills resolve cleanly.
- **Host-native parallel/subagent fallback:** When Antigravity parallel subagent dispatch or isolation is unavailable in the active session, workflows fall back to `SEQUENTIAL` (`no_host_isolation` / `sequential_host_fallback` per [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md)) and record `SINGLE_AGENT_LIMIT` / `UNKNOWN` where independent review is required.

## 2. Global vs. project-specific behavior & coexistence

- **Project scope wins:** Repository-level `AGENTS.md`, `GEMINI.md`, `.agents/rules/*.md`, `.agents/skills/`, and `.agents/skills.json` override the global plugin baseline within that project; `b3 install product` remains optional for team-committed repo bindings.
- **Prevent duplicated roots:**
  - Do **not** keep duplicate B3 skills in `~/.gemini/config/skills/` or `~/.agents/skills/`, or a second plugin directory with `"name": "b3-harness"` under `~/.gemini/config/plugins/` (`verify` flags each with `COEXISTENCE_WARNING:`).
  - **Cursor coexistence:** Installing global Cursor (`~/.cursor/`) alongside the global Antigravity plugin (`~/.gemini/config/plugins/b3-harness/`) shares one canonical `B3_HOME` cleanly with zero cross-host warnings. In a shared per-product repo, use `b3 install product --host cursor` (avoid creating repo `.agents/skills`) and keep the global Antigravity plugin active.
- **Untracked plugin files:** Plain `install`/`update` refuses to overwrite untracked generated files (`UPDATE_CONFLICT`). Back up any local changes, then run `b3 install antigravity --force` to adopt them into `.b3-plugin-manifest` (or remove/move colliding files first).

## 3. Alternative local & product setup modes

### Working inside this B3 checkout

No `.agents/skills` junction is needed (and **do not** add `.agents/skills` alongside generated `.agents/skills.json`). Generate and verify `.agents/skills.json`:

```bash
b3 sync --host antigravity
b3 sync --host antigravity --verify-only
```

- **Fail-closed `.agents/skills.json` ownership (`OWNERSHIP_UNKNOWN`):** Existing `.agents/skills.json` files without `.agents/.b3-skills-manifest.sha256` are never adopted silently, even if their contents resemble B3 defaults. Back up any local edits and run `b3 sync --host antigravity --force` once to record ownership; subsequent normal `b3 sync --host antigravity` and `--verify-only` runs then work without `--force`.

### Optional product repository attach (`b3 install product`)

```bash
b3 install product --product-root /path/to/your-product --host antigravity
```

## 4. Remote Agents (Linux Sandbox)

During provisioning, run the [Linux source build](../README.md#build-from-source-on-linux-and-macos). In an air-gapped sandbox, stage a trusted native Linux binary and matching checkout before restricting access, then set `B3_VERSION`, `B3_EXPECTED_COMMIT`, `B3_HOME` and `PATH`. Use `--release-dir` only with a verified bundle for the native target.

From the product root in the same shell, attach the adapter. Use a writable `B3_STATE_DIR` outside the worktree. Apply this preflight to staged/offline binaries too; stop on any failure before product or global plugin installation. Keep the canonical checkout separate from the install destination; do not ignore mismatches or dirty source warnings.

```bash
set -euo pipefail
export B3_STATE_DIR="${B3_STATE_DIR:-$HOME/.b3/state}"
[ "${B3_VERSION:-}" = "v2.9.10" ]
: "${B3_HOME:?Set B3_HOME to the clean pinned canonical checkout}"
repo_root=$(git -C "$B3_HOME" rev-parse --show-toplevel)
[ "$(cd "$B3_HOME" && pwd -P)" = "$(cd "$repo_root" && pwd -P)" ]
head=$(git -C "$B3_HOME" rev-parse HEAD)
tag=$(git -C "$B3_HOME" rev-parse "refs/tags/v2.9.10^{commit}")
source_status=$(git -C "$B3_HOME" status --porcelain --untracked-files=all --ignored)
[ "$head" = "$tag" ]
: "${B3_EXPECTED_COMMIT:?Set the independently verified full release commit from the official release/tag record}"
[ "$head" = "$B3_EXPECTED_COMMIT" ]
[ -z "$source_status" ]
version=$(b3 --version)
[ "$version" = "b3 2.9.10" ]
B3_SKIP_CONFIG_INIT=1 b3 install product --product-root . --b3-home "$B3_HOME" --host antigravity
```

For a global plugin install with writable `~/.gemini/config`, replace the final command with `B3_SKIP_CONFIG_INIT=1 b3 install antigravity --b3-home "$B3_HOME"`.

- **Same-session resume vs. cross-session recovery:** Within one active remote sandbox, `B3_STATE_DIR` stores `current/<wt-key>` and `b3 guard run-check --resume-packet`. Across sessions, preserve `B3_STATE_DIR` **only** when host volume persistence is verified, and always validate repo identity (`repo_common_dir`), `product_root`, `b3_home`, `task_spec_fingerprint`, and worktree ownership before resuming. Never silently trust stale local paths from an earlier sandbox (`run-check` fails closed on `product_root_mismatch`, `b3_home_mismatch`, or repo-identity mismatch).
- **Safe degradation:** If host subagent delegation or `~/.gemini/config` write access is unavailable, use repo-local `b3 install product --host antigravity` and degrade to `SEQUENTIAL` (`no_host_isolation` / `sequential_host_fallback`) + `SINGLE_AGENT_LIMIT`.

## 5. Known limitations & honest verification boundary

- **UI lifecycle grants:** Antigravity stores user enable/disable state in `~/.gemini/config/config.json`. Enable, disable, or review the plugin in Antigravity UI (`[B3 Harness](customization://b3-harness)`); `b3 install` never hand-edits `config.json`.
- **Filesystem vs. runtime discovery:** Automated native Rust tests prove file generation, Windows NTFS junction and POSIX symlink validity, SHA-256 parity, drift detection, conflict protection, coexistence warnings, and clean uninstall (`PASS`). Targeted in-workspace `/b3-ship` and subagent dispatch are recorded in [`../../research/validation/antigravity-host-v1.md`](../../research/validation/antigravity-host-v1.md); cross-project global plugin discovery (`rules/AGENTS.md`, `skills/`, `agents/*.md`), `actual_model`, and live IDE hooks remain **`UNKNOWN / INCOMPLETE`**.

## 6. Runtime smoke-test checklist (2 unrelated Antigravity projects)

Run this manual verification in two local repositories (`repo-a`, `repo-b`) that have **never** run `b3 install product`:
1. Confirm `b3 install global --action verify --host antigravity` exits `0` with `check.{plugin,rules,skills,commands,agents,skills_json}=OK` and zero `COEXISTENCE_WARNING:` lines.
2. Open `[B3 Harness](customization://b3-harness)` in Antigravity Customizations UI and verify the global plugin appears enabled with bundled rules, skills, and subagents.
3. **Skills discovery:** In `repo-a` and `repo-b`, ask a verification or debugging question and confirm matching B3 skills activate without local `.agents/skills` in the repo.
4. **Commands & workflows:** Trigger `/b3-plan` and `/b3-review` in both repos; confirm `B3_HOME` resolves via the global path in plugin `rules/AGENTS.md` without writing `.b3/home` or copying `skills/`.
5. **Rules precedence:** Add a temporary rule in `repo-a/AGENTS.md` or `repo-a/.agents/rules/` overriding a preference and confirm Antigravity honors the project rule over the global plugin baseline.
6. **Subagents:** Trigger an independent review (`b3-reviewer` or `b3-security-reviewer`) and verify read-only isolated findings return (or record `UNKNOWN / INCOMPLETE` / `SINGLE_AGENT_LIMIT` per [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md) if host subagent delegation is unavailable).
7. Run `git status` in both repos to confirm zero stray B3 modifications remain.

### Remote Agent cloud smoke test

1. Provision the Linux sandbox with the source build or staged Linux binary above. For v2.9.10, expect `b3 --version` to print `b3 2.9.10`.
2. Verify adapter state: `ls .agents/skills/b3-ship/SKILL.md` (for `b3 install product`) or `b3 install antigravity verify --b3-home "$B3_HOME"` (when `~/.gemini/config` is writable).
3. Negative control: with an isolated `B3_STATE_DIR`, run `b3 config validate` and `b3 guard new-run --repo-root . --namespace ship --slug cloud-smoke`. Immediately run `b3 guard run-check --repo-root . --namespace ship --resume-packet`; expect RC1 with `RUN_CHECK_FAIL: missing plan file`. This empty run is not a resumable Ship session. Positive control: use a separate fresh isolated state directory for an actual small Ship session with a persisted plan and progress, then resume that same run (same state directory, repository, product and B3 identities); validate the packet and record actual results, or NOT_VERIFIED if host execution/state persistence is unavailable. Separately trigger `/b3-plan` to observe runtime discovery; it does not materialize the preceding empty Ship run. Record observed runtime results under `research/validation/`.

## References

- [`../README.md`](../README.md)
- [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md)
- [`../../research/decisions/decision-011-product-repo-attach.md`](../../research/decisions/decision-011-product-repo-attach.md)
- [`../../research/decisions/decision-013-host-neutral-multi-host-layout.md`](../../research/decisions/decision-013-host-neutral-multi-host-layout.md)
- [`../../research/decisions/decision-017-global-cursor-integration.md`](../../research/decisions/decision-017-global-cursor-integration.md)
