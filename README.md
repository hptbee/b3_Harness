# B3 Harness — AI Coding Agent Harness for Cursor, Codex, Claude Code & Antigravity

**Official website:** [hptbee.github.io/b3_Harness](https://hptbee.github.io/b3_Harness/) · [Quick Start](https://hptbee.github.io/b3_Harness/#quick-start) · [Releases](https://github.com/hptbee/b3_Harness/releases)

A personal AI coding agent harness and AI-assisted software engineering system built on a **host-neutral canonical core** supporting **Cursor**, **Codex**, **Claude Code**, and **Antigravity**. The conceptual core (`25` canonical Agent Skills + `14` command-skills = `39` total `SKILL.md` files, `5` rules, `14` commands, `6` agents, workflows, review-loop, eval fixtures, research) stays portable and provider-neutral; thin host wrappers and adapters map it onto each product without duplicating prose.

B3 provides engineering workflows and deterministic checks for existing coding agents. The host runs the model and tools. The [roadmap](docs/roadmap.md) keeps external CLI integration conditional on a concrete need.

## Documentation navigation

| Topic | Canonical documentation |
| --- | --- |
| What B3 is & System Architecture (Diagram A) | [`docs/architecture.md`](docs/architecture.md), [`docs/engineering-philosophy.md`](docs/engineering-philosophy.md) |
| Installation, 4-Host Compatibility & Sync (Diagram B) | [`adapters/README.md`](adapters/README.md) ([Cursor](adapters/cursor/README.md), [Codex](adapters/codex/README.md), [Claude](adapters/claude/README.md), [Antigravity](adapters/antigravity/README.md)) |
| Commands, Skills & Subagent Roles | [`commands/README.md`](commands/README.md), [`skills/README.md`](skills/README.md), [`agents/README.md`](agents/README.md) |
| Workflows, Adaptive Dispatch & Review Loop (Diagrams C–E) | [`docs/ship-and-review-guide.md`](docs/ship-and-review-guide.md), [`workflows/README.md`](workflows/README.md), [`review-loop/README.md`](review-loop/README.md) |
| Configuration & Governance Policy (`config.toml` & `policy.toml`) | [`docs/configuration.md`](docs/configuration.md) |
| Context Routing & Evidence Lifecycle (Diagram H) | [`docs/context-routing.md`](docs/context-routing.md) |
| Native Guard Event Hooks (`b3 hook`) | [`docs/hooks.md`](docs/hooks.md), [`workflows/references/hook-integration.md`](workflows/references/hook-integration.md) |
| Evaluation & Optional Benchmarking (Diagram F) | [`docs/evaluation.md`](docs/evaluation.md), [`evals/README.md`](evals/README.md) |
| CI, Release Pipeline & Native CLI (Diagram G) | [`docs/ci-architecture.md`](docs/ci-architecture.md), [`scripts/README.md`](scripts/README.md) |
| Roadmap, Maturity, Ownership & Limitations | [`docs/roadmap.md`](docs/roadmap.md), [`docs/system-lifecycle.md`](docs/system-lifecycle.md), [`docs/precedence.md`](docs/precedence.md) |

## Repository layout

```text
b3_Harness/
├── AGENTS.md                 Universal always-on map (Cursor, Codex, Antigravity)
├── CLAUDE.md                 Thin @AGENTS.md bridge (Claude Code)
├── README.md                 Human-facing entry
├── rules/                    Portable rule bodies (source of meaning)
├── skills/                   25 canonical skills (Agent Skills SKILL.md)
├── commands/                 14 canonical user-facing /b3-* actions
├── agents/                   6 canonical planner / reviewer / fixer subagent specs
├── workflows/                Default product sequence, /b3-ship & /b3-research-ship lifecycles
├── review-loop/              Spec + orchestration procedure
├── knowledge/                Reusable internal knowledge
├── research/                 Provenance & architecture decisions
├── evals/                    YAML fixtures (not a runner)
├── adapters/                 4-host adapters, 14 command-skills & templates
├── scripts/                  Zero-Rust bootstrapper (bootstrap-b3.{ps1,sh}) & local CI preflight
├── config/                   Typed TOML config & policy templates (config.example.toml, policy.example.toml)
└── docs/                     Architecture, standards, contracts
```

Catalogs: [`skills/README.md`](skills/README.md), [`docs/engineering-philosophy.md`](docs/engineering-philosophy.md), [`docs/architecture.md`](docs/architecture.md), [`docs/configuration.md`](docs/configuration.md), [`docs/context-routing.md`](docs/context-routing.md). Universal map: [`AGENTS.md`](AGENTS.md).

## Why it exists

B3 aims to reduce unnecessary context, retries and manual coordination while keeping verification and independent review explicit. Adaptive autonomy matches guidance depth (`inline`, `notes`, `detailed`) to task uncertainty.

In the [v2.9.6 public review pilot](research/validation/v2-9-6-pilot-results.md), all six matched pairs tied. Both arms found all four seeded root causes. The exercise covered review only and provides no estimate of a reduction in review rounds, tokens or cost. The [v2.9.7 implementation comparison](research/validation/v2-9-7-extension-pilot-results.md) also tied (4/4 accepted in each arm); no general first-pass quality, recurrence or efficiency improvement is demonstrated.

## Early live pilot results (v2.9.4)

In a small Windows Antigravity pilot (three tasks, one attempt per arm), **B3 candidates passed 3/3 independent hidden acceptance checks at the task level; Native candidates passed 2/3**. Both arms passed their public tests on all three tasks. The distinguishing task was an async UI race: Native missed request cancellation, while B3 covered it before independent review.

The B3 runs had **observed pre-review spans of 95–183 seconds (mean 130 s)**, with recorded verification durations of 260–263 ms. These spans come from local run/receipt timestamps; Native start times were not recorded and sessions overlapped, so comparative speedup and full delivery latency remain unknown.

This is descriptive implementation evidence, not a completed end-to-end benchmark: B3 runs paused before independent review, Native observation boundaries were incomplete, filesystem isolation was partial, and model inheritance, token and cost savings remain unverified. See the [full pilot results and limitations](research/validation/v2-9-4-antigravity-pilot-results.md) and [evaluation protocol](docs/evaluation.md).

## Host-neutral core, 4-host activation

Skills are Agent Skills (`SKILL.md`) stored canonically under `skills/` (`25` domain & engineering skills) plus `14` thin `adapters/command-skills/` (`39` total `SKILL.md` files), commands under `commands/` (`14` `/b3-*` actions), subagent roles under `agents/` (`6` roles), and rule bodies under `rules/`. Each host consumes that single source of truth through `AGENTS.md` (and `CLAUDE.md` for Claude Code) plus gitignored activation files/links generated by the native `b3` CLI (`b3 sync`, `b3 install product`, `b3 install global`, `b3 install cursor`, `b3 install antigravity`).

Evidence over opinion. Progressive disclosure. Small composable skills. Research, then adapt — do not copy skill packs.

## Installation & Native CLI (`b3`)

Full per-host setup, coexistence guards, native binary distribution, and manual smoke checklists live in [`adapters/README.md`](adapters/README.md) (`adapters/{cursor,codex,claude,antigravity}/README.md`).

- **Windows x64** — [v2.9.10 release](https://github.com/hptbee/b3_Harness/releases/tag/v2.9.10): with the published native binary and `SHA256SUMS.txt`, run `.\scripts\bootstrap-b3.ps1 -Version v2.9.10` from the matching checkout.
- **Linux x64 and macOS arm64/x64** — run `bash scripts/bootstrap-b3.sh --version v2.9.10` from the matching checkout to install a checksummed published asset. For other targets or unavailable assets, [build from the pinned source](adapters/README.md#build-from-source-on-linux-and-macos) with `cargo build --release --locked`.
- **Before activation** — pair the binary with the matching `B3_HOME` checkout. See [release availability](adapters/README.md#release-availability) for setup and the [roadmap](docs/roadmap.md) for work in progress.
- **Native subcommands** include `b3 config <show|get|set|validate|init>`, `b3 guard <cmd>`, `b3 hook <run|install|uninstall|verify|status>`, `b3 pr <cmd>`, `b3 sync --host <host>`, `b3 install <product|cursor|antigravity|global>` and `b3 context <measure|resolve>`. Install Git for repository operations and authenticate `gh` for GitHub PR operations.
- **Machine-global install (Cursor & Antigravity):**
  ```bash
  b3 install global --action install --host all
  # For one host, run either `b3 install cursor` or `b3 install antigravity`.
  # actions: install, verify, update, uninstall (supports --dry-run, --force)
  ```
  `b3 install global`, `b3 install product`, and `b3 sync` initialize missing `~/.b3/config.toml` from [`config/config.example.toml`](config/config.example.toml) without overwriting existing preferences (`docs/configuration.md`).
- **Inside this B3 checkout:**
  - Cursor / Codex / Claude Code / Antigravity: `b3 sync --host <cursor|codex|claude|antigravity>` generates gitignored local activation links or `.agents/skills.json` without mixing conflicting discovery roots (`b3 sync --host <host> --verify-only` checks existing activation).
- **Attach a separate product repo:** `b3 install product --product-root <product-root> --host <host>` writes `.b3/home` + thin host bridge/links without copying `skills/` ([`decision-011`](research/decisions/decision-011-product-repo-attach.md), [`decision-013`](research/decisions/decision-013-host-neutral-multi-host-layout.md)).

## Architecture

Definitions: [`docs/architecture.md`](docs/architecture.md). Operating notes: [`AGENTS.md`](AGENTS.md). Conflicts: [`docs/precedence.md`](docs/precedence.md).

```text
Rules constrain → Skills provide methods → Commands start work
 → Agents isolate roles → Verification / review-loop check
 → Lessons → Knowledge
```

**Profiles** add personal context and are not created yet (`knowledge/personal/` holds background). **Adapters** map the canonical core onto Cursor, Codex, Claude Code, and Antigravity; they must not fork meaning. **Typed advisory preferences** live in Git-ignored `~/.b3/config.toml` (and optional `<project>/.b3/config.toml`) from [`config/config.example.toml`](config/config.example.toml), separated strictly from trunk-tracked governance policy in `<project>/.b3/policy.toml` ([`config/policy.example.toml`](config/policy.example.toml)); see [`docs/configuration.md`](docs/configuration.md).

## Research → knowledge → skills

```text
External sources → research/ → knowledge/ → skills / rules / workflows
```

`research/` is intake plus `validation/` evidence. `knowledge/` is what the system knows. Skill `references/` are task aids. Method: [`docs/research-methodology.md`](docs/research-methodology.md). Evolution: [`docs/system-lifecycle.md`](docs/system-lifecycle.md). Lessons do **not** automatically become rules.

## Standalone commands, review & review loop

- **Standalone commands** ([`commands/README.md`](commands/README.md#practical-distinctions-and-examples), `7` core standalone of `14` total commands): `/b3-plan`, `/b3-implement`, `/b3-debug`, `/b3-research` (read-only Q&A/comparison; no research-ship state), `/b3-audit` (read-only baseline review of unchanged files; empty diff OK), `/b3-refactor` (scoped refactor/cleanup/measured optimization; no `/b3-ship` escalation), `/b3-verify`.
- **Single-pass `/b3-review`** ([`commands/b3-review.md`](commands/b3-review.md) / [`code-review/SKILL.md`](skills/engineering/code-review/SKILL.md)): local diff/branch review, read-only GitHub PR inspection, or optional `--post` via [`pr-feedback/SKILL.md`](skills/engineering/pr-feedback/SKILL.md) (use `/b3-audit` for unchanged-file baseline inspection).
- **PR feedback (`/b3-pr-resolve`, `/b3-pr-reply`, `/b3-pr-comment`)** ([`pr-feedback/SKILL.md`](skills/engineering/pr-feedback/SKILL.md)): single-writer PR thread/comment lifecycle via native `b3 pr <fetch|reconcile|reply|resolve|comment>`.
- **Iterative `/b3-review-loop`** ([`review-loop/strategy.md`](review-loop/strategy.md)): self-sufficient loop orchestrator; normative contracts in [`review-loop/spec.md`](review-loop/spec.md) and [`review-loop/models.md`](review-loop/models.md).

## Full lifecycles (`/b3-ship` & `/b3-research-ship`)

- **`/b3-ship`** ([`workflows/ship.md`](workflows/ship.md)): `Preflight → Plan → [Scope → Build → Verify → Review → Commit] → Finalize` with native `b3 guard` checks, 4-mode adaptive parallel waves ([`workflows/references/dispatch-naming.md`](workflows/references/dispatch-naming.md)), `b3-verify-v1` receipts, risk-tiered independent review, and atomic commits (checkpoints in user state `~/.b3/state/<repo-key>/ship/runs/<run_id>/`).
- **`/b3-research-ship`** ([`workflows/research-ship.md`](workflows/research-ship.md)): research-first Phases A–K with SHA-256 source provenance (`b3 guard evidence-check`), dual Research/Engineering/Editorial gates, and provider-neutral `b3 guard merge-policy-check` under `~/.b3/state/<repo-key>/research-ship/runs/<run_id>/`.
- **Diagrams & walkthrough:** [`docs/ship-and-review-guide.md`](docs/ship-and-review-guide.md). CLI catalog: [`scripts/README.md`](scripts/README.md).

## Context budget, validation & evaluation

- **Static budgets & routing:** `b3 context measure --strict` enforces static context caps; conditional MCP routing (`0 B` always-on) is documented in [`docs/context-routing.md`](docs/context-routing.md).
- **Behavioral & eval suites:** native Rust unit and integration tests run via `cargo test` (`tests/`); bootstrapper & preflight scripts and CLI reference live in [`scripts/README.md`](scripts/README.md), and YAML schema cases live under `evals/` ([`evals/README.md`](evals/README.md), [`docs/evaluation.md`](docs/evaluation.md)).
- **Personal background & maturity:** [`knowledge/personal/engineering-context.md`](knowledge/personal/engineering-context.md) (personal preference ≠ rule; `profiles/` stays uncreated), [`docs/roadmap.md`](docs/roadmap.md), and [`docs/system-lifecycle.md`](docs/system-lifecycle.md).

**Present rules:** `engineering-principles`, `verification`, `portability`, `evidence-and-provenance`, `simplest-correct`.
