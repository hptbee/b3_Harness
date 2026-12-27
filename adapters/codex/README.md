# Codex adapter

**Status:** implemented adapter; live runtime skill discovery in a fresh Codex session remains `UNKNOWN / INCOMPLETE` until observed and recorded (`research/validation/codex-host-v1.md`).

> **Native binary:** When the release publishes the matching asset or a verified offline bundle is available, obtain `b3` once via [`../../scripts/bootstrap-b3.ps1`](../../scripts/bootstrap-b3.ps1) / [`../../scripts/bootstrap-b3.sh`](../../scripts/bootstrap-b3.sh) (zero-Rust checksum-verified bootstrapper) or build from a fresh isolated checkout of the pinned tag with `cargo build --release --locked`. [v2.9.5](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.5) has no Linux/macOS prebuilt; on Unix replace the download step below with the source build and install the resulting native binary to the chosen user-writable bin directory before checking `b3 --version`.

## This repo → Codex

| Core | Codex mapping |
| --- | --- |
| `AGENTS.md` | Primary operating file; merged chain subject to ~32 KiB default cap |
| `rules/*.md` | Referenced from `AGENTS.md` — do not duplicate prose |
| `skills/` | Exposed through gitignored flattened `.agents/skills/<name>` via `b3 sync --host codex` |
| `commands/` + `adapters/command-skills/` | Exposed as `$b3-ship`, `$b3-research-ship`, `$b3-plan`, `$b3-implement`, `$b3-debug`, `$b3-research`, `$b3-audit`, `$b3-review`, `$b3-refactor`, `$b3-verify`, `$b3-review-loop`, `$b3-pr-resolve`, `$b3-pr-reply`, `$b3-pr-comment` in `.agents/skills/<name>` + prompt routing |
| `agents/*.md` | Role prompt source for delegated planner/reviewer/fixer/security/architecture/performance work (read-only is prompt-enforced unless host-sandboxed) |

Review-loop model slots stay host-configured (`review-loop/models.md`, `~/.b3/config.toml`). Do not hard-code vendor model names in skill bodies.

## Setup

### Inside this B3 checkout

Create the local gitignored flattened `.agents/skills/<name>` index (core `skills/` + `adapters/command-skills/`):

```bash
b3 sync --host codex
b3 sync --host codex --verify-only
```

> **Coexistence notes:**
> - `b3 sync --host codex` refuses to run while `.cursor/skills` exists (Cursor cross-loads `.agents/skills` and duplicates skills) unless `--force` is passed.
> - If `.agents/skills.json` is generated for Antigravity (`b3 sync --host antigravity`) while `.agents/skills/` exists, Antigravity may read both.

### Separate product repository

```bash
b3 install product --product-root /path/to/product --host codex
```

Writes `.b3/home`, thin `AGENTS.md` (when missing), `.b3/pr-feedback/`, `.b3/config.toml`, and `.agents/skills` in `.gitignore` (runtime state lives under `~/.b3/state/<repo-key>/`, or `$B3_STATE_DIR`), and a gitignored flattened `.agents/skills/<name>` index (one junction/symlink per B3 skill plus command skills such as `b3-ship`). Pass `B3_SKIP_CONFIG_INIT=1` in CI or ephemeral containers to avoid seeding `~/.b3/config.toml`.

### Codex Cloud (Current Reusable Environments & Legacy)

**1. Current Codex Cloud (Reusable Environments, Install Script, Start Skill, Network Secrets & Saved VM State):**

Codex Cloud provisions reusable container environments using an **Install Script** (for toolchains/packages, optionally backed by **Network Secrets** for allowlisted HTTPS/443 domains without exposing raw tokens during execution), optional **Start Skill** checks/hooks on container start or resume, and **saved VM state recoverable for up to 7 days** by default (retention applies to the saved VM working state, not permanent Git history — commit verified changes back to your branch).

*Install Script (fail-fast, writable `B3_HOME`, idempotent across re-runs & authenticated for private repos):*

```bash
set -euo pipefail
export B3_VERSION="vX.Y.Z"
export B3_HOME="${B3_HOME:-$HOME/.local/share/b3_Harness}"
mkdir -p "$(dirname "$B3_HOME")" "$HOME/.local/bin"

# Transient private-repo credentials (no tokens written to .git/config or remote URLs)
git_auth_args=()
if [ -n "${GH_TOKEN:-${GITHUB_TOKEN:-}}" ]; then
  if command -v gh >/dev/null 2>&1; then
    gh auth setup-git >/dev/null 2>&1 || true
  else
    git_auth_args=(-c 'credential.helper=!f() { printf "username=x-access-token\npassword=%s\n" "${GH_TOKEN:-$GITHUB_TOKEN}"; }; f')
  fi
fi

# Idempotent tag checkout matching B3_VERSION
if [ -d "$B3_HOME/.git" ]; then
  git "${git_auth_args[@]}" -C "$B3_HOME" fetch --depth 1 origin "refs/tags/${B3_VERSION}:refs/tags/${B3_VERSION}"
  git -C "$B3_HOME" checkout --detach "refs/tags/${B3_VERSION}"
else
  git "${git_auth_args[@]}" clone --depth 1 --branch "$B3_VERSION" https://github.com/hptbee/b3_Harness.git "$B3_HOME"
fi

# Verify canonical B3_HOME checkout matches pinned release before activating
[ "$(git -C "$B3_HOME" describe --tags --exact-match)" = "$B3_VERSION" ]

# Download & SHA-256 verify b3 (`bootstrap-b3.sh` uses GH_TOKEN/GITHUB_TOKEN if set, or --release-dir offline)
# Choose this bootstrap only when the pinned release includes your native target.
"$B3_HOME/scripts/bootstrap-b3.sh" --version "$B3_VERSION" --install-dir "$HOME/.local/bin"
# Otherwise REPLACE the preceding command (not a retry/fallback) with a pinned source build.
# For that path, choose a fresh dedicated checkout for B3_HOME before running this setup;
# do not build from a reused dirty checkout or inherited local build configuration.
# source_status=$(git -C "$B3_HOME" status --porcelain --untracked-files=all --ignored)
# [ -z "$source_status" ]
# (cd "$B3_HOME" && cargo build --release --locked)
# mkdir -p "$HOME/.local/bin" && install -m 755 "$B3_HOME/target/release/b3" "$HOME/.local/bin/b3"
export PATH="$HOME/.local/bin:$PATH"
[ "$(b3 --version)" = "b3 ${B3_VERSION#v}" ]

# Attach the product repo without seeding personal ~/.b3/config.toml
B3_SKIP_CONFIG_INIT=1 b3 install product --product-root . --b3-home "$B3_HOME" --host codex
```

*Start Skill / container resume environment:*

```bash
export PATH="$HOME/.local/bin:$PATH"
export B3_HOME="${B3_HOME:-$HOME/.local/share/b3_Harness}"
export B3_STATE_DIR="/tmp/b3-state"
export B3_SKIP_CONFIG_INIT=1
```

**2. Codex Cloud Legacy (One-Shot Setup Script → Offline Agent Execution):**

In legacy single-task Codex Cloud environments where a privileged **Setup Script** phase strips secrets and disables internet before **Agent Execution**, run the same idempotent install block in Setup Script and set `PATH`, `B3_HOME`, `B3_STATE_DIR=/tmp/b3-state`, and `B3_SKIP_CONFIG_INIT=1` for offline agent turns.

- **Discovery & Start Skill checks:** Codex reads `AGENTS.md` and `.agents/skills/<name>` (`$b3-ship`, `$b3-plan`, etc.) locally with zero Rust toolchain or runtime network required; Start Skill startup checks can run `b3 --version` and `b3 guard run-check --resume-packet` cleanly.
- **Safe degradation:** When isolated parallel subagents or outbound internet are unavailable (including air-gapped Network Secrets restrictions), B3 degrades cleanly to `SEQUENTIAL` (`no_host_isolation` / `sequential_host_fallback` per [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md)) and records `SINGLE_AGENT_LIMIT` / `UNKNOWN` where independent review is required. Remote `b3 pr` / `gh` operations cannot run offline and remain `UNKNOWN / INCOMPLETE`.
- **Same-session / saved VM resume vs. cross-session recovery:** While an active container or Codex Cloud's saved VM state (recoverable up to 7 days) persists at the same paths, `B3_STATE_DIR` retains `current/<wt-key>` and `b3 guard run-check --resume-packet`. Across fresh VMs or unverified storage, preserve `B3_STATE_DIR` **only** where host persistence is verified, and always validate repo identity (`repo_common_dir`), `product_root`, `b3_home`, `task_spec_fingerprint`, and worktree ownership (`b3 guard run-check --resume-packet` / `resolve-run`) before resuming. Never silently trust stale local paths from an earlier sandbox.

## Capability & Verification Matrix

| Surface / Scenario | Tier | Details & Constraints |
| --- | --- | --- |
| `b3 sync --host codex`, `b3 install product --host codex`, `B3_STATE_DIR`, `B3_SKIP_CONFIG_INIT=1`, `bootstrap-b3.sh` | `VERIFIED` | Verified by native Rust tests (`adapters_and_hosts`, `bootstrap_lifecycle`, `state_home_worktrees`) for link/index parity, SHA-256 checksums, and state locking. |
| **Codex Cloud** (Current Reusable Environments: Install Script / Start Skill / Network Secrets / 7-day VM state + Legacy Setup Script) | `SUPPORTED BUT NOT LIVE-VERIFIED` | Idempotent repo-local provisioning, `.agents/skills/` indexing, `B3_STATE_DIR` resume checks, and offline agent execution are implemented; live Codex Cloud container run not yet observed. |
| Live fresh Codex CLI/IDE skill discovery (`$b3-ship`, `$b3-plan`, delegated reviewer/fixer) | `SUPPORTED BUT NOT LIVE-VERIFIED` | Adapter index is verified on disk; fresh-session runtime activation remains `UNKNOWN / INCOMPLETE` (`research/validation/codex-host-v1.md`). |
| Single-agent / offline / Network-Secrets-restricted execution (`no_host_isolation`, network disabled) | `DEGRADED` | Falls back to `SEQUENTIAL` + `SINGLE_AGENT_LIMIT` (blocks `HIGH`/`CRITICAL` review-loop `PASS`); remote `b3 pr` / `gh` checks stay `UNKNOWN / INCOMPLETE`. |
| Cross-target live bootstrap, `arm64` Linux prebuilts, `--separate-git-dir`, stale sandbox path reuse | `UNSUPPORTED` | Fails closed: `bootstrap-b3.sh` allows `--dry-run` only cross-target; `arm64` Linux builds from source; `run-check` rejects mismatched `repo_common_dir` / `product_root` / `b3_home`. |

### Codex Cloud smoke test

1. In the **Install Script** (or Legacy **Setup Script**), run the idempotent setup block once on a fresh container and re-run it on the provisioned environment; confirm both succeed and verify `b3 --version` matches `vX.Y.Z` plus `ls .agents/skills/b3-ship/SKILL.md`.
2. In **Start Skill** / Agent Execution (with `B3_STATE_DIR=/tmp/b3-state`), run `b3 guard new-run --repo-root . --namespace ship --slug cloud-smoke`, `b3 guard run-check --resume-packet`, and `b3 config validate`; if testing saved VM state (<= 7 days), resume the task and verify `b3 guard run-check --resume-packet` succeeds cleanly.
3. Ask Codex to invoke `$b3-plan` on a small read-only task and confirm `AGENTS.md` + `.agents/skills/` activate cleanly without `HIGH`/`CRITICAL` `PASS` fabrication if single-agent (`SINGLE_AGENT_LIMIT`).
4. Record observed results under `research/validation/`.

## Command and role routing

- `b3-ship` on Codex is `$b3-ship` (`adapters/command-skills/b3-ship/SKILL.md`), installed as `.agents/skills/b3-ship`. It routes directly in 1 hop to `{B3_HOME}/workflows/ship.md` without an intermediate `commands/b3-ship.md` hop or duplicating the procedure.
- For planning or review-loop delegation, pass `agents/b3-planner.md`, `b3-reviewer.md`, `b3-fixer.md`, `b3-security-reviewer.md`, `b3-architecture-reviewer.md`, or `b3-performance-reviewer.md` to an isolated delegated agent when available. Parent remains orchestrator.
- **Host-native parallel/subagent fallback:** When Codex runs without isolated parallel subagents, degrade cleanly to `SEQUENTIAL` (`no_host_isolation` / `sequential_host_fallback` per [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md)) and record `SINGLE_AGENT_LIMIT` / `UNKNOWN` where independent review is required.

## Thin by design

CLI flags and Codex-only config stay here. Core rules and skill procedures remain host-agnostic.

## References

- [`../README.md`](../README.md)
- [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md)
- `research/sources/openai-codex-customization.md`
- `research/decisions/decision-013-host-neutral-multi-host-layout.md`
