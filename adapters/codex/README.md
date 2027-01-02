# Codex adapter

**Status:** implemented adapter; live runtime skill discovery in a fresh Codex session remains `UNKNOWN / INCOMPLETE` until observed and recorded (`research/validation/codex-host-v1.md`).

> **Native binary** — check [release availability](../README.md#release-availability) before installing. Use the verified installer for a published native target or [build from a fresh pinned checkout](../README.md#build-from-source-on-linux-and-macos) with `cargo build --release --locked`. Keep `B3_HOME` aligned with the binary.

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

**Install Script or legacy Setup Script**

Run the [Linux source build](../README.md#build-from-source-on-linux-and-macos) in the provisioning phase, while Git and Cargo can access their inputs. For private repositories, use the environment's authorized credentials or Network Secrets during provisioning only. For an offline image, pre-stage a trusted Linux binary and its matching canonical checkout and set `B3_VERSION`, `B3_EXPECTED_COMMIT`, `B3_HOME` and `PATH` as in the build instructions.

From the product root in the same shell, attach the adapter. Set `B3_STATE_DIR` to a writable, run-specific path outside the worktree if the default is unavailable. The preflight below also applies to offline images; stop on any failure before installing. Keep the canonical checkout separate from the product/install destination, and do not ignore mismatches or dirty source warnings.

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
B3_SKIP_CONFIG_INIT=1 b3 install product --product-root . --b3-home "$B3_HOME" --host codex
```

**Start Skill or offline agent execution**

Restore the same `PATH`, `B3_VERSION`, `B3_EXPECTED_COMMIT`, `B3_HOME` and `B3_STATE_DIR` in the execution environment. The native CLI and local skill files work without Cargo or a network connection. Check `b3 --version`, `AGENTS.md` and `.agents/skills/b3-ship/SKILL.md` before using `$b3-ship` or `$b3-plan`. Use `b3 guard run-check --resume-packet` only when resuming an existing run.

- **Safe degradation:** When isolated parallel subagents or outbound internet are unavailable (including air-gapped Network Secrets restrictions), B3 degrades cleanly to `SEQUENTIAL` (`no_host_isolation` / `sequential_host_fallback` per [`../../workflows/references/dispatch-naming.md`](../../workflows/references/dispatch-naming.md)) and records `SINGLE_AGENT_LIMIT` / `UNKNOWN` where independent review is required. Remote `b3 pr` / `gh` operations cannot run offline and remain `UNKNOWN / INCOMPLETE`.
- **Resume** — reuse `current/<wt-key>` only when the workspace and state volume persist at the same paths. Validate the repository, product root, harness home, task fingerprint and worktree ownership before continuing. Start a fresh run if identity checks fail or the state is gone. Commit verified changes to the working branch before discarding a sandbox.

## Capability & Verification Matrix

| Surface / Scenario | Tier | Details & Constraints |
| --- | --- | --- |
| `b3 sync --host codex`, `b3 install product --host codex`, `B3_STATE_DIR`, `B3_SKIP_CONFIG_INIT=1`, `bootstrap-b3.sh` | `VERIFIED` | Verified by native Rust tests (`adapters_and_hosts`, `bootstrap_lifecycle`, `state_home_worktrees`) for link/index parity, SHA-256 checksums, and state locking. |
| **Codex Cloud** (Current Reusable Environments: Install Script / Start Skill / Network Secrets / saved VM state + Legacy Setup Script) | `SUPPORTED BUT NOT LIVE-VERIFIED` | Idempotent repo-local provisioning, `.agents/skills/` indexing, `B3_STATE_DIR` resume checks, and offline agent execution are implemented; live Codex Cloud container run not yet observed. |
| Live fresh Codex CLI/IDE skill discovery (`$b3-ship`, `$b3-plan`, delegated reviewer/fixer) | `SUPPORTED BUT NOT LIVE-VERIFIED` | Adapter index is verified on disk; fresh-session runtime activation remains `UNKNOWN / INCOMPLETE` (`research/validation/codex-host-v1.md`). |
| Single-agent / offline / Network-Secrets-restricted execution (`no_host_isolation`, network disabled) | `DEGRADED` | Falls back to `SEQUENTIAL` + `SINGLE_AGENT_LIMIT` (blocks `HIGH`/`CRITICAL` review-loop `PASS`); remote `b3 pr` / `gh` checks stay `UNKNOWN / INCOMPLETE`. |
| Cross-target live bootstrap, `arm64` Linux prebuilts, `--separate-git-dir`, stale sandbox path reuse | `UNSUPPORTED` | Fails closed: `bootstrap-b3.sh` allows `--dry-run` only cross-target; `arm64` Linux builds from source; `run-check` rejects mismatched `repo_common_dir` / `product_root` / `b3_home`. |

### Codex Cloud smoke test

1. Repeat provisioning and attachment in a disposable product checkout. For v2.9.10, expect `b3 --version` to print `b3 2.9.10` and confirm `.agents/skills/b3-ship/SKILL.md` exists.
2. Negative control: with an isolated `B3_STATE_DIR`, run `b3 config validate` and `b3 guard new-run --repo-root . --namespace ship --slug cloud-smoke`. Immediately run `b3 guard run-check --repo-root . --namespace ship --resume-packet`; expect RC1 with `RUN_CHECK_FAIL: missing plan file`. This empty run is not a resumable Ship session. Positive control: in a separate fresh isolated state directory, run an actual small Ship session that persists its plan and progress, then resume that same run (same state directory, repository, product and B3 identities); validate the packet and record the actual result. If state persistence or host execution is unavailable, report NOT_VERIFIED.
3. Separately ask Codex to invoke `$b3-plan` on a small read-only task and confirm `AGENTS.md` + `.agents/skills/` activate cleanly without `HIGH`/`CRITICAL` `PASS` fabrication if single-agent (`SINGLE_AGENT_LIMIT`). A standalone plan request does not materialize the preceding empty Ship run.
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
