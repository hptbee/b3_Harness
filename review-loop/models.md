# Model / role slots & Adaptive Quality Tiering

Portable contract. This file does **not** name vendor models. Hosts differ (Cursor, Codex, Claude Code, Antigravity). Optional personal/project TOML configuration lives in `~/.b3/config.toml` (`B3_CONFIG_PERSONAL`) and `<project>/.b3/config.toml` (template: [`../config/config.example.toml`](../config/config.example.toml); CLI: `b3 config <show|get|set|validate|init>` with canonical `b3 config get --route`; guide: [`../docs/configuration.md`](../docs/configuration.md)). Host dispatch and inheritance follow the [shared mapping](../adapters/README.md#native-model-and-reasoning-dispatch).

## Three slots (`/b3-review-loop`)

| Slot | Default | Responsibility | Must not |
| --- | --- | --- | --- |
| **Orchestrator** | Current session | Size, dispatch, finding log, iteration, **stop** | Review and fix in the same pass |
| **Reviewer** | Isolated subagent if host allows; else hat-change | One review pass; findings only | Edit code; declare loop PASS / INCOMPLETE / STOP |
| **Fixer** | Isolated subagent if host allows; else hat-change | Validate findings; minimal edit; run verification | Declare loop PASS / INCOMPLETE / STOP; re-review the whole PR |

Only the **orchestrator** declares `PASS`, `INCOMPLETE`, `STUCK`, or STOP. Reviewer and Fixer return work products (findings, diffs, verification evidence).

## Adaptive 3-Tier LLM Routing & Bounded Escalation (`/b3-ship`, `/b3-research-ship` & `/b3-review-loop`)

`b3 config get --route` resolves model and optional reasoning effort across **3 LLM tiers** (`economy`, `balanced`, `advanced`) based on **complexity, risk, and role** (never size alone; optimize total verified-PR cost, never omit mandatory `CRITICAL`/contract coverage). Deterministic `b3 guard` CLI checks remain **0-token** structural gates outside LLM tiering.

| LLM Tier | Typical Roles / Tasks | Guardrails |
| --- | --- | --- |
| **`advanced`** | `Orchestrator` (`Plan`, `Scope`), hard debugging, `b3-reviewer`, `b3-architecture-reviewer`, `b3-security-reviewer`, `b3-performance-reviewer`, `risk >= HIGH` floor | `risk >= HIGH` sets `effective_band = high`. Resolve any downgrade warning before relying on required capability. |
| **`balanced`** | Multi-file implementation, shared-contract integration, substantial refactoring, medium-complexity review/fixes | Pair with `approach/T00N.md`, `verify-run`, and independent review |
| **`economy`** | Bounded `inline`/`notes` coding, small surgical `Fixer` edits, routine tests, docs (`risk < HIGH`) | Protected by `verify-run`, `mechanical-check`/`symbol-check`, and independent `Reviewer` |

**Routing & Bounded Escalation (`src/config.rs` / `docs/configuration.md`):**
- **Modes (`models.routing`):** `"adaptive"` (complexity + `risk >= HIGH` floor), `"fixed"` (first entry in `models.roles.<role>`), or `"native"` (host-inherited). An explicit invocation-level `--inherit` flag overrides all three modes for that invocation (and matching `--run-id`/`--namespace` resumed runs) without adding a persistent mode, TOML key, or env var, bypassing escalation and emitting `dispatch_overrides: {}` (`codex`/`claude_code`) or `{"model": "inherit"}` (`cursor`/`antigravity`). Availability uses `models.fallback` (`"next"` \| `"native"`) and records model and effort separately as host-confirmed, `INHERITED`, or `UNKNOWN`.
- **Bounded escalation (`evaluate_escalation`):** when `models.auto_escalate = true` and the role pool has `> 1` entry, advance to a distinct available model or effort at most `models.max_escalations` (`0..=2`) **only** on reasoning/risk triggers (`repeated_reasoning_failure`, `design_contradiction`, `systemic_review_finding`, `complexity_increase`, `risk_increase`, `hypotheses_exhausted`).
- **Non-reasoning failures never escalate:** `ordinary_test_failure`, `missing_dependency`, `environment_setup`, `flaky_infra`, `network_failure`, and `baseline_failure` never advance the tier.

Do not put vendor model IDs in `spec.md`, `strategy.md`, skills, or this file. Configure them in `~/.b3/config.toml`, `<project>/.b3/config.toml`, or host-local agent files (never tracked `agents/*.md` — see [`../adapters/cursor/README.md`](../adapters/cursor/README.md)).

## Default: one session

Committed agent frontmatter uses `model: inherit` on Reviewer and Fixer: same model as parent session, **strict hat-change** if the host cannot isolate subagents.

```text
Reviewer pass: no edits
Fixer pass: no loop outcome
Orchestrator: merge log, gate, stop
```

## Dispatch

Each **review** pass → Reviewer. Each **fix** pass → Fixer. After fixes, a **fresh** Reviewer pass on current code — not “did we fix R001?”

If subagents cannot be launched: keep the three hats in one session. Do not collapse review+fix into one mixed pass.

Adapter index: [`../adapters/cursor/README.md`](../adapters/cursor/README.md), [`../adapters/claude/README.md`](../adapters/claude/README.md).
