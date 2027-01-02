# Adapters

B3 uses a **host-neutral canonical core** (`rules/`, `skills/`, `commands/`, `agents/`, `workflows/`, `review-loop/`) mapped onto **Cursor**, **Codex**, **Claude Code**, and **Antigravity** without duplicating prose.

## Release availability

Use the [v2.9.10 release assets](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.10) to choose an installation path. The [release workflow](../.github/workflows/release.yml) published Windows x64, Linux x64, macOS arm64 and macOS x64 assets and `SHA256SUMS.txt` for v2.9.10. Download only an actually published matching asset and its `SHA256SUMS.txt`; use a trusted pinned source build if a matching asset is unavailable. Keep a matching canonical checkout (`B3_HOME`). Verify the intended full release commit from the official release/tag record before provisioning; do not assume a tag alone proves the commit.

- **Windows x64** — from the root of the v2.9.10 checkout, set `$env:B3_HOME = (Get-Location).Path` and run `.\scripts\bootstrap-b3.ps1 -Version v2.9.10`. The [installer](../scripts/bootstrap-b3.ps1) verifies the binary against `SHA256SUMS.txt` and checks its version. Add the directory containing the reported `dest` file to `PATH` and confirm `b3 --version` prints `b3 2.9.10`.
- **Linux x64 and macOS arm64/x64** — from the matching v2.9.10 checkout, run `bash scripts/bootstrap-b3.sh --version v2.9.10`. Add the reported binary directory to `PATH` and confirm `b3 --version` prints `b3 2.9.10`. Use the pinned source build below for other targets or unavailable assets. Stop on a failed checksum or version check.
- **Offline** — pre-stage a trusted native build with the matching canonical checkout, or use a [verified offline bundle](#upgrade-rollback-binarycanonical-compatibility--offlineauthenticated-distribution) for the target.

### Build from source on Linux and macOS

Run this Bash block during provisioning with Git and a trusted Rust/Cargo toolchain. Let the script resolve a clean pinned versioned checkout and create a unique fresh build directory under your user account. Keep both outside the product tree and free of inherited project-specific Cargo configuration. For private access, configure a temporary Git credential helper in the provisioning environment. Keep tokens out of clone URLs and `.git/config`.

```bash
set -euo pipefail
export B3_VERSION=v2.9.10
: "${B3_EXPECTED_COMMIT:?Set the independently verified full release commit from the official release/tag record}"
export B3_HOME="$HOME/.local/share/b3_Harness-$B3_VERSION"
mkdir -p "$(dirname "$B3_HOME")"
if [ ! -e "$B3_HOME" ]; then
  git clone --depth 1 --branch "$B3_VERSION" https://github.com/hptbee/b3_Harness.git "$B3_HOME"
fi

head=$(git -C "$B3_HOME" rev-parse HEAD)
tag=$(git -C "$B3_HOME" rev-parse "refs/tags/$B3_VERSION^{commit}")
source_status=$(git -C "$B3_HOME" status --porcelain --untracked-files=all --ignored)
if [ "$head" != "$tag" ] || [ "$head" != "$B3_EXPECTED_COMMIT" ] || [ -n "$source_status" ]; then
  echo "Expected a clean checkout of the pinned release. Use a fresh directory." >&2
  exit 1
fi

host=$(rustc -vV | awk '/^host: / { print $2 }')
[ -n "$host" ]
build_dir=$(mktemp -d "$HOME/.local/share/b3-build-$B3_VERSION.XXXXXXXX")
(cd "$B3_HOME" && cargo build --release --locked --target "$host" --target-dir "$build_dir")
bin="$build_dir/$host/release/b3"
[ -x "$bin" ]
version=$("$bin" --version)
[ "$version" = "b3 ${B3_VERSION#v}" ]
export PATH="$build_dir/$host/release:$PATH"
printf '%s\n' "$version"
printf 'Verified release directory: %s\n' "$build_dir/$host/release"
```

The build directory is unique per invocation and stays outside the checkout. Explicitly targeting the actual Rust host triple and verifying the exact output executable prevents a stale binary or a configured default target from satisfying the check. If a check fails, preserve local work and provision a new directory. For a new shell, restore `B3_VERSION`, `B3_EXPECTED_COMMIT`, `B3_HOME` and prepend the exact reported verified release directory to `PATH` before attaching a product; do not substitute a previous build directory or an arbitrary binary with the same name.

Do **not** commit duplicate skill, command, or agent trees under `.cursor/`, `.agents/`, `.claude/`, or `.codex/`. Only canonical `AGENTS.md` (plus the minimal `CLAUDE.md` `@AGENTS.md` bridge for Claude Code) lives in the source repo; local discovery links and `.agents/skills.json` are gitignored and generated on demand by `b3 sync` or `b3 install`.

## Multi-host installation & activation

### Diagram B — Multi-Host Installation & Activation

```mermaid
flowchart TD
    src["Canonical B3 Source: AGENTS.md, CLAUDE.md, rules/, skills/, adapters/command-skills/, commands/, agents/"]

    cmd_global["b3 install global (or b3 install cursor / antigravity)"]
    cmd_product["b3 install product --host cursor, codex, claude, or antigravity"]
    cmd_sync["b3 sync --host cursor, codex, claude, or antigravity"]

    src --> cmd_global
    src --> cmd_product
    src --> cmd_sync

    out_cursor_g["Cursor Global: ~/.cursor/{skills,commands,agents,b3-user-rules.txt,b3-home}"]
    out_anti_g["Antigravity Global: ~/.gemini/config/plugins/b3-harness/ + ~/.gemini/config/skills.json"]
    out_models["User-Owned Config: ~/.b3/config.toml (seeded by install/sync, preserved on update/uninstall)"]

    cmd_global --> out_cursor_g
    cmd_global --> out_anti_g
    cmd_global -->|"seeds if missing"| out_models

    out_product["Project Attach: .b3/home, AGENTS.md or CLAUDE.md, .cursor/commands/*.md, .agents/skills/*, .claude/{skills,agents}"]
    out_sync["Local Checkout (Gitignored): .cursor/{skills,commands,agents,rules}, .agents/skills.json, .agents/skills/*, .claude/{skills,agents}"]

    cmd_product --> out_product
    cmd_sync --> out_sync

    subgraph BOUND["Ownership, Conflict, and User-Owned Boundaries"]
        b_sha["SHA-256 Sidecars & Manifests: matching .b3-*-manifest* upgrades cleanly without --force"]
        b_fail["Fail-Closed Conflicts: unmanaged or edited files trigger OWNERSHIP_UNKNOWN / UPDATE_CONFLICT (--force once)"]
        b_coex["Coexistence Guards: refuse Cursor roots alongside .agents/skills or .claude/skills unless --force"]
        b_user["User-Owned Never Overwritten: ~/.b3/config.toml (B3_CONFIG_PERSONAL), custom skills.json entries, unmanaged .cursor/rules/*.mdc"]
    end

    cmd_global -.->|"enforces"| b_sha
    cmd_product -.->|"enforces"| b_coex
    cmd_sync -.->|"enforces"| b_fail
    out_models -.-> b_user
```

## Host path matrix

| Host | Rules / context | Skills | Commands | Subagents |
| --- | --- | --- | --- | --- |
| **Cursor** | `AGENTS.md` + generated gitignored `.cursor/rules/*.mdc` (`@rules/*.md`, `alwaysApply: true` for hard global rules; or global `~/.cursor/b3-user-rules.txt` via `b3 install cursor`). Optional native Bugbot & personal rule migration: [`cursor/README.md`](cursor/README.md#6-optional-bugbot-integration--personal-rule-migration) | Gitignored `.cursor/skills` → `skills/` (or global `~/.cursor/skills/<name>` via `b3 install global --action install --host cursor`) | Gitignored `.cursor/commands` → `commands/` (product: `.cursor/commands/*.md`) | Gitignored `.cursor/agents` → `agents/` |
| **Codex** | `AGENTS.md` | Gitignored flattened `.agents/skills/<name>` (core `skills/` + `adapters/command-skills/`) | `adapters/command-skills/` (`$b3-ship`, `$b3-plan`, …) + prompt routing | Delegated role prompts from `agents/*.md` |
| **Claude Code** | `CLAUDE.md` (`@AGENTS.md`) | Gitignored flattened `.claude/skills/<name>` (core `skills/` + `adapters/command-skills/`) | Unified with skills (`adapters/command-skills/` via `.claude/skills/<name>`) | Gitignored `.claude/agents` → `agents/` |
| **Antigravity** | `AGENTS.md` (or plugin `rules/AGENTS.md`) | Generated gitignored `.agents/skills.json` (`b3 sync --host antigravity`), flattened `.agents/skills/<name>` (`b3 install product`), or plugin `skills/` | `adapters/command-skills/` via `.agents/skills.json` / plugin | Generated plugin `agents/*.md` (`subagent: true`, explicit `tools:`) or dynamic `define_subagent` |

**Host-native fallback:** All 4 hosts inherit [`../workflows/references/dispatch-naming.md`](../workflows/references/dispatch-naming.md); when a host session lacks parallel subagents or required isolation, B3 degrades cleanly to `SEQUENTIAL` (`no_host_isolation` / `sequential_host_fallback`) without altering canonical workflow meaning.

Cursor reads the canonical command files. Codex, Claude Code and Antigravity use the matching command skills, which reach the same method or workflow directly. The host-neutral CLI exposes routing, checks and PR operations that these procedures call. The host owns model selection support, parallel dispatch and the run's stopping decision.

Plan, bounded Research and baseline Audit finish at their requested outputs. Refactor chooses only the requested mode. Ship and Research Ship own delivery checkpoints. The PR feedback method owns operation-specific reads and mutation gates. This division keeps fast paths available on each host without requiring an extra command-loading hop.

## Native model and reasoning dispatch

Ship, Research Ship and the review loop consume the same [dispatch contract](../workflows/references/dispatch-naming.md). `b3 config get --route ... --json` returns a request for the parent to map into its active subagent tool. Check the tool's schema, permissions and model availability before dispatching. Capture effective model or effort from host metadata for that invocation when available. A targeted Codex Desktop smoke test confirmed `gpt-6.2-sol` at both `medium` and `high` in host-recorded child turn metadata. Other live effective model and effort selection remains `NOT_VERIFIED`.

- **Codex Desktop and CLI.** Prefer `dispatch_overrides` fields `model` and `reasoning_effort` when the active spawn tool exposes them. Follow its fork restrictions. B3 accepts `low`, `medium`, `high`, `xhigh`, `max`, and `ultra` for Codex. Availability depends on the client and model. Where dynamic fields are unavailable, an existing, user-configured local agent can declare `model` and `model_reasoning_effort`. B3 routing leaves local agent files untouched. [Codex subagents](https://learn.chatgpt.com/docs/agent-configuration/subagents), [CLI spawn implementation](https://github.com/openai/codex/blob/main/codex-rs/core/src/tools/handlers/multi_agents_v2/spawn.rs).
- **Codex Cloud.** Treat per-task model/effort overrides and custom-agent discovery as `NOT_VERIFIED`. Omit unsupported fields and allow native selection. Resolve mandatory capability separately before using a result. [Codex Cloud](https://learn.chatgpt.com/docs/cloud).
- **Cursor.** Use a host-recognized `requested_model` as supplied where the launch interface accepts it. Existing custom subagents accept native model IDs and bracket parameters such as `[effort=high,context=300k]` in the `model` value. Omit a separate effort field. Use the task card to confirm the effective model when available. [Subagent model configuration](https://docs.grok.com/build/agents-window/subagents).
- **Claude Code.** A non-fork `Agent` invocation can use `effort` starting at Claude Code 2.1.292. Forward `model` and `effort` only where exposed. B3 accepts `low`, `medium`, `high`, `xhigh`, and `max`, subject to model support. Existing custom-agent YAML can set `effort`. `CLAUDE_CODE_EFFORT_LEVEL` can override it and the invocation. [Claude Code subagents](https://code.claude.com/docs/en/sub-agents#choose-an-effort-level).
- **Antigravity.** Native custom subagents document `inherit`, `flash` and `pro` model tiers. Use a tier where the active interface accepts it, or let the host select. Dynamic workflows expose a model selector and have their own supported tier list. The CLI's session effort setting applies to the session. The documented subagent interfaces expose no separate effort argument. [Custom subagents](https://antigravity.google/docs/subagents/), [Dynamic Workflows](https://antigravity.google/docs/dynamic-workflows/).

When an override cannot be applied, preserve native selection and report the limitation to the parent. Set `INCOMPLETE` if mandatory quality coverage cannot be demonstrated, even when an inherited worker returns a result.

### Invocation-level `--inherit` per host

Passing `--inherit` on any B3 command forwards `--inherit` to `b3 config get --route ... --json`, bypassing `config.toml` routing (`adaptive`/`fixed`), tiers, role pools, fallback, and automatic escalation across all phases, dispatches, review iterations, and resumed runs (`invocation_inherit: true` in `{RUN_DIR}/progress.md` is enforced on subsequent route calls **only** when matching `--run-id <id> --namespace <ship|research-ship>` is supplied for the same active run, isolating concurrent sessions and namespaces in the same worktree). It sets `requested_model: "inherit"`, never modifies `config.toml` or shared/global agent files, never silently substitutes another model, and reports `actual_model: "UNKNOWN"` / `actual_reasoning_effort: "UNKNOWN"` (and `INCOMPLETE` in capability-gated routes unless confirmed) whenever inheritance is unverified or conflicted:

- **Codex Desktop / CLI:** `dispatch_overrides` is `{}` (omit `model` and `reasoning_effort` on spawn so child inherits parent session model/effort). Avoid selecting a user-pinned local custom agent with hardcoded `model`/`model_reasoning_effort`.
- **Claude Code:** `dispatch_overrides` is `{}` (omit `model` and `effort` on `Agent` calls). Inspects `.claude/agents/b3-*.md` / `~/.claude/agents/b3-*.md` for static `model:` pins or unreadable/symlinked files, checks external `CLAUDE_CODE_EFFORT_LEVEL` env overrides (reporting `actual_reasoning_effort: "UNKNOWN"` + `CAPABILITY_WARNING`), and records effective values only from host metadata (`INHERITED`/`UNKNOWN`).
- **Cursor:** `dispatch_overrides` is `{"model": "inherit"}`. `b3 config get --route ... --inherit` inspects materialized `.cursor/agents/b3-*.md` / `~/.cursor/agents/b3-*.md` frontmatter (failing closed as `UNKNOWN` on symlinks/oversized/unreadable files, plus personal `config.toml` fallback) for static `model:` pins and emits a `CAPABILITY_WARNING` (`actual_model`/`actual_reasoning_effort: "UNKNOWN"`): dispatch via canonical role prompt or explicit `model: "inherit"` rather than the static-pinned agent definition, and never rewrite `~/.cursor/agents/*.md` at runtime.
- **Antigravity:** `dispatch_overrides` is `{"model": "inherit"}`. `b3 config get --route ... --inherit` inspects materialized `~/.gemini/config/plugins/b3-harness/agents/b3-*.md` frontmatter (failing closed as `UNKNOWN` on symlinks/oversized/unreadable files, plus personal `config.toml` fallback) for static `model:` pins and emits a `CAPABILITY_WARNING` (`actual_model`/`actual_reasoning_effort: "UNKNOWN"`): prefer dynamic subagent invocation with `Model: "inherit"` instead of the static-pinned plugin agent, and never rewrite plugin agent files at runtime.
- **Unsupported / unverified hosts (e.g., `generic`, `codex_cloud`, `cursor_cli`):** `b3 config get --route ... --inherit` emits an explicit `CAPABILITY_WARNING` and `actual_model: "UNKNOWN"` / `actual_reasoning_effort: "UNKNOWN"` stating host inheritance capability is unverified/unsupported; verify from host metadata or record `UNKNOWN`/`INCOMPLETE` without falling back to a different model.

## Per-host docs

| Adapter | File |
| --- | --- |
| Cursor | [`cursor/README.md`](cursor/README.md) |
| Codex | [`codex/README.md`](codex/README.md) |
| Claude Code | [`claude/README.md`](claude/README.md) |
| Antigravity | [`antigravity/README.md`](antigravity/README.md) |

## Local checkout activation (`b3 sync`)

```bash
b3 sync --host cursor
b3 sync --host codex
b3 sync --host claude
b3 sync --host antigravity
```

- On Windows, `b3 sync` creates unprivileged NTFS junctions via native `DeviceIoControl`; on macOS/Linux, it creates POSIX symlinks.
- Supports `--dry-run`, `--verify-only`, `--force`, and `--repo-root <dir>`.
- **Coexistence guards & unmanaged preservation:** `b3 sync` refuses (unless `--force`) to create `.cursor/skills` alongside `.agents/skills` or `.claude/skills` (Cursor cross-loads those roots and duplicates skills), warns when `.agents/skills` coexists with generated `.agents/skills.json` (Antigravity reads both), and never overwrites user-owned `.cursor/rules/*.mdc` or customized `.agents/skills.json` without `--force`. There is intentionally no unguarded `all` target.
- **Ownership & fail-closed conflict guards:** Files tracked by matching SHA-256 sidecars (`.agents/.b3-skills-manifest.sha256` or `.cursor/rules/.b3-rules-manifest.sha256`) and unmodified generated Cursor rule wrappers upgrade cleanly without `--force`; unmanaged `.agents/skills.json` or `.cursor/rules/*.mdc` without SHA-256 sidecars, locally modified files, and untracked global installs fail closed (`OWNERSHIP_UNKNOWN`, `OWNERSHIP_MODIFIED`, or `UPDATE_CONFLICT`) and require `--force` once to adopt ownership.
- **Exit `1`** on missing sources, wrong links, or non-empty non-link content. Filesystem success is not runtime host-discovery `PASS`.

## Product repository attach (`b3 install product`)

B3 drives work in a separate product repository without copying `skills/`:

```bash
b3 install product --product-root /path/to/product --host cursor
b3 install product --product-root /path/to/product --host codex
b3 install product --product-root /path/to/product --host claude
b3 install product --product-root /path/to/product --host antigravity
```

Writes gitignored `{product}/.b3/home.local` (resolved ahead of legacy `.b3/home`, leaving any Git-tracked legacy `.b3/home` untouched with `LEGACY_POINTER_NOTICE` migration guidance), `{product}/AGENTS.md` (when missing), and adds `.b3/home.local`, `.b3/pr-feedback/`, and `.b3/config.toml` to `.gitignore` (runtime state lives under `~/.b3/state/<repo-key>/`; track `.b3/policy.toml`; supports `--b3-home <dir>`, `--dry-run`, and `--force`). Host specifics:
- **cursor:** refuses existing `.agents/skills` or `.claude/skills` (unless `--force`); writes `.cursor/commands/*.md` (refreshed idempotently when unmodified) and `.cursor/README.md`.
- **codex / antigravity:** writes gitignored flattened `.agents/skills/<name>` (core `skills/` + `adapters/command-skills/`); does not touch `.cursor/`.
- **claude:** writes thin `CLAUDE.md` (`@AGENTS.md`, when missing), gitignored flattened `.claude/skills/<name>`, and gitignored `.claude/agents` → `{B3_HOME}/agents`; does not touch `.cursor/`.

## Machine-global installation (`b3 install global`)

Install, verify, update, or uninstall global B3 integration across **Cursor** (`~/.cursor/`), **Antigravity** (`~/.gemini/config/plugins/b3-harness/`), or both from one canonical `B3_HOME`:

```bash
b3 install global --action install --host cursor
b3 install global --action install --host antigravity
b3 install global --action install --host all
b3 install global --action verify --host all
```

Host-specific commands (`b3 install cursor` and `b3 install antigravity`) stay independent, share filesystem/hashing/manifest/discovery primitives via `src/adapters/`, support `install`, `verify`, `update`, `uninstall`, `--dry-run`, and `--force`, and are documented in [`cursor/README.md`](cursor/README.md) and [`antigravity/README.md`](antigravity/README.md).

## Upgrade, Rollback, Binary/Canonical Compatibility & Offline/Authenticated Distribution

- **Upgrade & `--rollback`:** [`../scripts/bootstrap-b3.ps1`](../scripts/bootstrap-b3.ps1) / [`../scripts/bootstrap-b3.sh`](../scripts/bootstrap-b3.sh) atomically replace the active binary while backing up the prior binary to `.prev` (and `--rollback` / `-Rollback` restores `.prev` after a 5 s bounded `--version` smoke check; cross-target checks are restricted to `--dry-run` / `-DryRun` only).
- **Binary and canonical checkout** — for an upgrade or rollback, prepare a separate checkout of the matching tag, point `B3_HOME` at it and confirm `b3 --version` before updating adapters or running `b3 sync`. The CLI warns when `Cargo.toml` and the binary disagree. A binary rollback restores only the executable. Keep the previous checkout available and preserve user edits when updating adapters.
- **Authenticated & offline distribution:** For private GitHub repositories, bootstrap scripts prefer authenticated `gh release download` (`GH_TOKEN` / `GITHUB_TOKEN` or `gh auth status`) before falling back to `curl` / HTTP. For air-gapped or offline installs, pass `--release-dir <dir>` / `-ReleaseDir <dir>` pointing to a local bundle containing `b3-<target>[.exe]` and `SHA256SUMS.txt`, paired with a matching canonical `B3_HOME` checkout.

## Cloud & Ephemeral Sandbox Setup + Session Resume

Ephemeral Linux cloud containers (**Codex Cloud** reusable environments or legacy setup/agent phases, and **Antigravity Remote Agents**) separate provisioning from restricted execution:

- **Provisioning** — follow the [pinned source build](#build-from-source-on-linux-and-macos) or stage a trusted native binary and matching `B3_HOME` before execution is restricted. Run the product attachment step for [Codex Cloud](codex/README.md#codex-cloud-current-reusable-environments--legacy) or [Antigravity Remote Agents](antigravity/README.md#4-remote-agents-linux-sandbox) from the product root. Restore `PATH` and `B3_HOME` in each execution environment.
- **Ephemeral state (`B3_STATE_DIR`):** Set `B3_STATE_DIR=/tmp/b3-state` (or a writable run-scoped directory outside the Git worktree) when `~/.b3/state` is read-only or ephemeral.
- **Same-session resume vs. cross-session recovery:**
  - *Same-session resume* preserves `current/<wt-key>`, run artifacts, and `b3 guard run-check --resume-packet` inside the active container lifecycle.
  - *Cross-session recovery* must preserve `B3_STATE_DIR` **only** when host volume persistence is verified, and `b3 guard run-check` / `resolve-run` always validates repo identity (`repo_common_dir`), `product_root`, `b3_home`, `task_spec_fingerprint`, and worktree ownership before resuming. Never silently trust stale local paths from an earlier sandbox; mismatched container paths fail closed (`product_root_mismatch`, `b3_home_mismatch`, or repo-identity mismatch) and require a fresh run.

## Capability & Verification Matrix

| Surface / Environment | Tier | Verified / Expected Behavior & Constraints | Reproducible Smoke Check |
| --- | --- | --- | --- |
| Native CLI & deterministic adapters (`b3 sync`, `b3 install`, `b3 guard`, `b3 config`, `bootstrap-b3.{sh,ps1}`) | `VERIFIED` | Local checks are recorded in the [release history](../CHANGELOG.md). Native suites (`adapters_and_hosts`, `bootstrap_lifecycle`, `state_home_worktrees`, `eval_contracts`) cover links, checksums and state locks. See the release record for platforms actually exercised. | `cargo test --test adapters_and_hosts --test bootstrap_lifecycle --test state_home_worktrees` |
| Targeted in-workspace Antigravity (`/b3-ship` & subagent dispatch) | `VERIFIED` | Observed in [`../research/validation/antigravity-host-v1.md`](../research/validation/antigravity-host-v1.md). | See [`antigravity/README.md`](antigravity/README.md) §6 |
| **Codex Cloud** (Current Reusable Environments: Install Script / Start Skill / Network Secrets / saved VM state + Legacy Setup Script) | `SUPPORTED BUT NOT LIVE-VERIFIED` | Idempotent adapter attach, `B3_SKIP_CONFIG_INIT=1`, `B3_STATE_DIR`, saved-VM resume checks, and `SEQUENTIAL` fallback are implemented; live Codex Cloud container execution is not yet observed. | See [`codex/README.md`](codex/README.md#codex-cloud-smoke-test) |
| **Antigravity Remote Agents** (Linux sandbox + `--release-dir` / global or product attach) | `SUPPORTED BUT NOT LIVE-VERIFIED` | Use a pinned Linux source build or trusted staged bundle, `B3_STATE_DIR` and a plugin or product install. Live remote execution remains unverified. | See [`antigravity/README.md`](antigravity/README.md#remote-agent-cloud-smoke-test) |
| Live fresh Codex skill discovery, cross-project Antigravity plugin loading, `actual_model`, live IDE hooks | `SUPPORTED BUT NOT LIVE-VERIFIED` | File/manifest generation passes automated checks; live IDE/CLI runtime activation remains unverified until recorded under `research/validation/`. | [`codex/README.md`](codex/README.md) / [`antigravity/README.md`](antigravity/README.md) §6 |
| Single-agent / non-isolated cloud or offline sessions | `DEGRADED` | Lacks parallel subagent isolation or network/`gh` access; degrades to `SEQUENTIAL` (`no_host_isolation` / `sequential_host_fallback`), records `SINGLE_AGENT_LIMIT` (blocks `HIGH`/`CRITICAL` `PASS`), and leaves remote `b3 pr` checks `UNKNOWN / INCOMPLETE`. | `b3 guard check-wave` / `workflows/references/dispatch-naming.md` |
| Cross-target live bootstrap, `arm64` Linux prebuilts, `--separate-git-dir` / custom `[core] worktree`, symlinked config/policy, stale sandbox path reuse | `UNSUPPORTED` | Fails closed: `bootstrap-b3.sh` restricts cross-target to `--dry-run`; `arm64` Linux builds from source (`cargo build --release --locked`). Detached Git topologies return `STATE_UNSAFE`; mismatched `repo_common_dir` / `product_root` / `b3_home` blocks resume. | `./scripts/bootstrap-b3.sh --dry-run` / `b3 guard run-check --resume-packet` |

Representative live IDE workflow validation is OPTIONAL from v2.9.7 under the [release validation policy](../docs/roadmap.md#release-validation-policy), and was DEFERRED_BY_OWNER / NOT_VERIFIED for the v2.9.7 campaign. Native adapter tests, installation/configuration, filesystem discovery and mapping, Windows/Linux native validation and applicable macOS platform validation remain mandatory. Optional live checks do not supersede native tests or independent verification.

## Opt-in Event Hooks (`b3 hook install`)

B3 supports optional, opt-in native event hooks (`b3 hook install [--dry-run]`, `verify`, `status`, `uninstall`) backed directly by canonical `src/guard/*` primitives and configured via `[hooks]` in personal `~/.b3/config.toml` (`B3_CONFIG_PERSONAL`), `B3_HOOK_MODE`, or CLI `--mode` (`"enforce"` | `"audit"` | `"off"`). Project `<project>/.b3/config.toml` `[hooks]` is ignored with a warning (per `src/config.rs`).

- **Cursor (`.cursor/hooks.json`), Claude Code (`.claude/settings.json`), Codex (`.codex/hooks.json`), and Antigravity (`.agents/hooks.json` / `~/.gemini/config/hooks.json`):** Support opt-in Tier 0 pre-tool/file/command guards (`<10 ms`, `0` Git calls) and Tier 1 advisory/completion hooks via native host protocols; live IDE runtime execution remains **`NOT_VERIFIED`**.
- **Local Git hooks (`pre-commit`, `pre-push`, `pre-merge-commit`):** Installed in repo-contained local `core.hooksPath` or `<git-common-dir>/hooks/` (never mutating global `core.hooksPath`), chaining user hooks via `<hook>.b3-user` and delegating to `guard::precommit` and `guard::merge_policy`; local hooks do not replace server-side branch protection. Setting `hooks.mode: off` never bypasses mandatory workflow `b3 guard` gates.

Full matrices, threat model, and troubleshooting: [`../docs/hooks.md`](../docs/hooks.md) and [`../workflows/references/hook-integration.md`](../workflows/references/hook-integration.md).

Layout decision: [`../research/decisions/decision-013-host-neutral-multi-host-layout.md`](../research/decisions/decision-013-host-neutral-multi-host-layout.md) (supersedes `decision-009-cursor-native-layout.md`), global host integration: [`../research/decisions/decision-017-global-cursor-integration.md`](../research/decisions/decision-017-global-cursor-integration.md).
