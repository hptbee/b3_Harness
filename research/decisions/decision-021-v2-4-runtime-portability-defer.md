# Decision 021: v2.4 Runtime Portability & Execution Control — T001 Entry-Gate Deferral

**Status:** DEFER (`2026-12-05`; conditional [roadmap Phase 6](../../docs/roadmap.md) T001 entry gate not satisfied)  
**Baseline:** `origin/main` at `8289c888d1b5899426c93b4aefacf153ef5b82c0` (`feat: v2.3.0 Production Readiness & Environment Engineering (#81)`); Cargo package `2.3.0` (`0` external dependencies).

## Decision

**DEFER** production implementation of the v2.4 external runtime boundary (`T002–T008`) and the `2.4.0` release candidate bump (`VT01`, `AC01`, `VT24`). No concrete, authorized external coding-agent CLI/runtime and unmet workflow requirement currently exist to justify adding a runtime interface, mock harness, or control abstraction.

Per the v2.4 conditional entry gate and [engineering philosophy](../../docs/engineering-philosophy.md), completing T001 with an evidence-grounded **DEFER** preserves zero-overhead host execution across existing adapters and avoids speculative framework layers, duplicate schedulers, or synthetic compatibility claims.

## Verified T001 Baseline & Environment Probe

Observed directly against `origin/main` (`8289c888d1b5899426c93b4aefacf153ef5b82c0`) on `2026-12-05`:

| Probe | Observed Evidence |
| --- | --- |
| Package & dependencies | `Cargo.toml`: `version = "2.3.0"`, `[dependencies]` empty (`0` dependencies) |
| Canonical portfolio | `25` canonical skills (`skills/`), `14` command-skills (`adapters/command-skills/`), `39` total `SKILL.md`, `14` `/b3-*` command files in `commands/` (plus `commands/README.md`), `5` agent roles (`agents/`, excluding `agents/README.md`) |
| Static context budget | `b3 context measure --strict`: `always_on_total = 13765 B` (`AGENTS.md=2555 B`, `rules=5236 B`, `39` skill frontmatters `5974 B`), `warnings = 0`, `telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)` |
| Releases & tags | Local/remote tags: `v2.0.0`, `v2.1.0`, `v2.2.0`; latest published GitHub release: `v2.2.0` (`v2.3.0` merged in `#81` at `8289c88`, untagged and unpublished) |
| GitHub Actions | `gh api repos/hptbee/b3_Harness/actions/permissions`: `{"enabled":false,"sha_pinning_required":false}` (remote cross-OS CI did not auto-run on `v2.3.0` merge) |
| External coding-agent CLI probe (`PATH`) | `MISSING`: `claude`, `codex`, `agy`, `opencode`, `aider`, `goose`, `gemini`. `FOUND`: `cursor` (`cursor.cmd`, already-supported host IDE — not a new external runtime), `gh`, `cargo`, `rustc` |
| Private/custom runtime authorization | None specified or authorized by the owner |

## Native Control Surface & Gap Audit

An inspection of `b3 guard --help`, [architecture](../../docs/architecture.md), [ship workflow](../../workflows/ship.md), and [system lifecycle](../../docs/system-lifecycle.md) shows that `b3` already provides the deterministic admission, scheduling, ownership, verification, and acceptance seam cleanly separated from host LLM execution:

- **Planning & DAG readiness:** `plan-check`, `fingerprint`, `check-freshness`
- **Scheduling & single-writer admission:** `run-check` (`--packet`, `--resume-packet`, critical-path `eligible_candidates` priority ordering), `check-wave` (`--partition`), `check-worktree` (`--health`), `run-dispatch` (`record`, `exit --host-confirmed`), `new-run`, `resolve-run`
- **Verification, review & commit gates:** `verify-run`, `verify-check`, `mechanical-check`, `diff-scope`, `symbol-check`, `review-inventory`, `review-ledger`, `evidence-check`, `precommit`, `merge-policy-check`
- **Host activation & hooks:** `b3 sync`, `b3 install`, `b3 config`, `b3 hook` (`runtime_token_telemetry=UNKNOWN(host_owned)`)

**Architectural conclusion:** A thin authorized external caller can already invoke existing `b3 guard` CLI contracts directly (consuming exit codes, compact packets, and JSON decisions) without introducing a second scheduler, workflow DSL, daemon, or parallel state store. Existing hosts (**Cursor**, **Codex**, **Antigravity**, **Claude Code**) already cover host-executed workflows, and the only unverified gap in recent work is live execution on already-designed Linux/cloud environments — not a missing runtime API.

### Audit Dispositions (`KEEP` / `FIX` / `DEFER`)

| Scope | Disposition | Rationale |
| --- | --- | --- |
| Existing `src/guard/`, `src/adapters/`, `src/config.rs`, `src/pr/`, bootstrap scripts, workflows | **KEEP** | All v2.3 hardening and native invariants (`INV01–INV10`) are already intact in `8289c88`; zero Rust or adapter edits needed without a confirmed integration target |
| Stale `v2.3 (in progress)` status in canonical docs | **FIX** | Reconcile `docs/roadmap.md`, `docs/system-lifecycle.md`, and `docs/evaluation.md` with merged `8289c88` while keeping `v2.3.0` tagging/publication, Linux runtime, live cloud/IDE hosts, Actions CI, and billed tokens `NOT_VERIFIED` / `UNKNOWN` |
| `T002–T008` (runtime boundary contract, control integration, policy mapping, mock suite, real runtime run, live outcome telemetry, `2.4.0` RC bump) | **DEFER** | Trigger gate unmet: no authorized non-covered external coding-agent CLI/runtime or concrete unmet workflow need exists |

## Smallest Candidate Contract (Documented Only — Not Implemented)

If T001 later transitions to `GO`, the candidate boundary stays strictly minimal, capability-oriented, and external to `src/guard/`:

| Responsibility | Authority | Minimum Contract / Invariant |
| --- | --- | --- |
| Admission, readiness, ownership, freshness, verification, review acceptance | Native `b3 guard` (`INV01–INV03`, `INV06`) | Caller consumes existing `plan-check`, `run-check --packet`, `check-wave`, `run-dispatch`, `verify-run`/`verify-check`, `mechanical-check`, `review-ledger`, `precommit` |
| Required runtime capabilities | External runtime / thin caller (`INV04–INV05`) | `discover_capabilities` (explicit supported/unsupported/unknown), `execute_task` (bound to run/task/worktree/dispatch identity & `task_spec_fingerprint`; no shell interpolation of untrusted payloads), `observe_status` (confirmed facts only; timeout != exit), `collect_result` (bounded artifact/result refs validated independently by `b3`) |
| Optional runtime capabilities | External runtime (`INV07`) | `cancel` (ownership released only on runtime-confirmed termination), `resume` (validated via `run-check --resume-packet` & identity checks), `model_and_usage` (requested vs observed actual model distinct; absent usage stays `UNKNOWN`) |
| Secrets, provider endpoints, proprietary flags | Authorized external environment (`INV08–INV09`) | Never stored in canonical B3 files, `src/guard/`, or public adapters; existing 4 host paths remain unaffected (`0` overhead added) |

## Prerequisites to Revisit (`DEFER` -> `GO`)

To lift this deferral and begin `T002`, provide all of the following:

1. **Concrete Authorized External Runtime & Unmet Need:** Name one non-duplicate external coding-agent CLI/runtime permitted for testing (excluding wrappers around already-supported interactive IDE flows unless testing a real boundary gap) and document the exact workflow requirement current host activation cannot satisfy.
2. **Verified Runtime Surface:** Inspect and record its CLI/tool invocation flags, permission model, lifecycle status/cancellation/resume signals, and machine/network constraints.
3. **v2.3 Release Disposition Confirmation:** Clarify whether `v2.3.0` tagging and cross-OS/Linux CI verification should complete before cutting any subsequent release branch.

## Consequences

- **Retained:** `Cargo.toml` stays at `2.3.0` (`0` dependencies); `always_on_total` stays at `13765 B` (`warnings: 0`); zero unexercised runtime abstractions or speculative mocks enter the codebase.
- **Honest Release State:** `v2.4.0` is **not** started or release-ready (`DEFERRED` at T001); `v2.3.0` code is merged at `8289c88` while tagged publication, cross-OS CI (`enabled: false`), Linux runtime execution, and live host/cloud telemetry remain `NOT_VERIFIED`.
