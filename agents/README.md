# Agents

Agents are specialized roles. They answer: **who should handle this?**

Canonical role definitions live here (`agents/`). Cursor maps them via `.cursor/agents` (`b3 sync --host cursor`), Claude Code via `.claude/agents` (`b3 sync --host claude`), Antigravity via plugin generation (`b3 install antigravity`), and Codex via delegated role prompts. Orchestration is `review-loop/strategy.md`. Skills stay shared; agents exist for **isolation**.

| Agent | Mandate | Why not a skill only |
| --- | --- | --- |
| [`b3-planner.md`](b3-planner.md) | Read-only spec + task planner (`spec-only`/`plan-only`/`spec+plan`); no edits/state/approval | Keeps heavy discovery/gap analysis out of Parent context on complex/high-risk work |
| [`b3-reviewer.md`](b3-reviewer.md) | One independent review pass; no edits | Isolation from the fixer |
| [`b3-fixer.md`](b3-fixer.md) | Validate then minimal fix + verification; no PASS | Isolation from the reviewer |
| [`b3-security-reviewer.md`](b3-security-reviewer.md) | Authn/z, trust boundaries | Isolation from implementer (decision-004) |
| [`b3-architecture-reviewer.md`](b3-architecture-reviewer.md) | Boundaries, unjustified complexity | Isolation from the author of the design |
| [`b3-performance-reviewer.md`](b3-performance-reviewer.md) | Material perf risks/regressions; evidence before optimize | Isolation on **hot-path** diffs only |

Skills stay shared (`api-security`, `simplest-correct`, `code-review`, `verification`, domain performance skills). Model slots: [`review-loop/models.md`](../review-loop/models.md) (3-tier routing & bounded escalation); optional TOML preferences: [`docs/configuration.md`](../docs/configuration.md) ([`config/config.example.toml`](../config/config.example.toml) + `~/.b3/config.toml`, `b3 config init` / `get --route`). Committed default is `model: inherit` on these files. Host model-slot materialization (`b3 install cursor|antigravity`): [`adapters/cursor/README.md`](../adapters/cursor/README.md), [`adapters/antigravity/README.md`](../adapters/antigravity/README.md).

Backlog (not created): frontend/test/UX reviewers — use `code-review` dimensions until isolation is needed in real use.

Do not treat this folder as a swarm. Independent review actually working in hosts (auto-delegation) is **NOT VERIFIED runtime-wide** (see [`research/validation/cursor-host-v3.md`](../research/validation/cursor-host-v3.md)); files live in canonical `agents/` and are mapped onto host discovery paths via `adapters/`.

## Dispatch naming

When dispatching, load [`workflows/references/dispatch-naming.md`](../workflows/references/dispatch-naming.md) once. Use stable `b3-*` logical aliases where supported; keep host-returned agent IDs for resume. This is not an always-on rule.
