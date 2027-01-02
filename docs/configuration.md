# Unified Configuration & Governance Policy

B3 separates **advisory user/project preferences** (`config.toml`) from **canonical trunk-only governance policy** (`policy.toml`) across two strict trust boundaries. All bounded TOML parsing, single-resolver preference resolution, adaptive model routing, `[hooks]` and `[context]` resolution, and CLI commands (`show|get|set|validate|init`) live natively in [`src/config.rs`](../src/config.rs), [`src/toml_lite.rs`](../src/toml_lite.rs), and [`src/guard/merge_policy.rs`](../src/guard/merge_policy.rs).

---

## 1. Two Strict Trust Boundaries

| Boundary | Canonical Files | Authority & Git Status | What It Controls | Cannot Do |
| --- | --- | --- | --- | --- |
| **Advisory Preferences** | Personal: `~/.b3/config.toml` (or `B3_CONFIG_PERSONAL`)<br>Project: `<project>/.b3/config.toml` (optional) | User- or local-repo-owned; **Git-ignored** per project (`git ls-files` validated on cold config paths). Resolved per field once per invocation with safe fallback. | Model routing/tiers/roles, bounded escalation, `planning` clarification heuristic, `parallel` concurrency/mode, `hooks` (personal/env/CLI only), `context` packet budgeting, `review` sizing & iteration/unit prefs. | Cannot override `[hooks]` from project `.b3/config.toml`, relax `.b3/policy.toml`, disable mandatory security/destructive gates, waive `HIGH`/`CRITICAL` independent review invariants, or mutate governance keys via `b3 config set` (`CONFIG_FORBIDDEN`). |
| **Canonical Governance Policy** | `<project>/.b3/policy.toml` | **Tracked in Git** and resolved strictly from **canonical trunk** (e.g., `origin/HEAD` / `origin/main` / `origin/master`). | `auto_merge`, `auto_merge_max_risk`, `protected_paths`, `allow_protected_paths`, `allowed_target_branches`, `require_ci`, `require_review`. | Cannot be overridden by `config.toml`, env vars, CLI `--override`, or unmerged PR/feature-branch edits (`policy_modified_in_pr` / `policy_not_in_authority`). |

> [!IMPORTANT]
> B3 is **TOML-only**. Symlinks, NTFS junctions/reparse points, UNC paths (`\\...`, `//...`), and control characters are rejected on all configuration and policy paths.

### Diagram 1 — Configuration 5-Layer Precedence & Trust Boundary

```mermaid
flowchart TD
    L1["1. Invocation Override (--override KEY=VALUE)"] -->|Valid| Use1["source=invocation"]
    L1 -->|Missing / Invalid| L2["2. Env Vars (B3_MODEL_ROUTING, B3_MAX_CONCURRENCY, B3_EXECUTION_MODE, B3_CLARIFICATION_GATE, B3_UNDERSTANDING_THRESHOLD, B3_HOOK_MODE, B3_CONTEXT_MODE)"]
    L2 -->|Valid| Use2["source=env"]
    L2 -->|Missing / Invalid| L3["3. Project Config (.b3/config.toml, Git-ignored; excludes [hooks])"]
    L3 -->|Valid| Use3["source=project"]
    L3 -->|Missing / Invalid| L4["4. Personal Config (~/.b3/config.toml or B3_CONFIG_PERSONAL)"]
    L4 -->|Valid| Use4["source=personal"]
    L4 -->|Missing / Invalid| L5["5. Built-in Defaults (B3Config::default)"]

    subgraph GOV["Governance Isolation (.b3/policy.toml on Canonical Trunk)"]
        Trunk["origin/HEAD or origin/main .b3/policy.toml"] -->|"git ls-tree / git show"| GuardMP["b3 guard merge-policy-check"]
    end

    L5 -.->|"CONFIG_FORBIDDEN on policy keys"| GuardMP
```

Field-level precedence: valid project values override personal preferences. Missing keys use the next valid layer. Unreadable files and invalid values warn and fall back (`review.sizing` validates `xs < s < m < l < xl` atomically and reverts the whole `[review.sizing]` group on violation).

---

## 2. Bounded TOML Parser & Schema Reference

[`src/toml_lite.rs`](../src/toml_lite.rs) parses a minimal safe TOML subset with zero external crate dependencies and hard resource bounds:

- Maximum document size: **256 KiB** (`MAX_TOML_BYTES`, checked via metadata before reading from disk)
- Maximum string literal: **4096 B**, array items: **256**, flat arrays only (**no nested arrays**), table depth: **6 segments**, max tables: **128**, max keys: **512**
- Rejects floats, dates, inline tables, multi-line strings, array-of-tables (`[[...]]`), duplicate keys/tables, and unescaped control chars.

Canonical templates: [`config/config.example.toml`](../config/config.example.toml) and [`config/policy.example.toml`](../config/policy.example.toml).

### 2.1 Advisory Preferences (`config.toml`)

| Section & Key | Type / Valid Values | Default | Env Var | Consumer |
| --- | --- | --- | --- | --- |
| `models.routing` | `"adaptive"` \| `"fixed"` \| `"native"` | `"adaptive"` | `B3_MODEL_ROUTING` | `route_model` |
| `models.auto_escalate` | `true` \| `false` | `true` | — | `evaluate_escalation` |
| `models.max_escalations` | Integer `0..=2` | `2` | — | `route_model`, `evaluate_escalation` |
| `models.fallback` | `"next"` \| `"native"` | `"next"` | — | `route_model` (`--available-models`) |
| `models.tiers.{economy,balanced,advanced}` or `models.hosts.<host>.<tier>` | `"auto"` or model ID | `"auto"` | — | `route_model` |
| `models.hosts.<host>.reasoning.<tier>` | Host-supported effort or `"inherit"` | Host default | — | `b3 config get --route` |
| `models.roles.<role>` (`[models.hosts.<host>.roles]`) | 1–3 tier/ID entries (`model:<id>` escape) | Role-specific (`main`, `planning`, `implementation`, `debugging`, `research`, `reviewer`, `fixer`, `security_reviewer`, `architecture_reviewer`, `performance_reviewer`) | — | `b3 config get --route`, `b3 install cursor\|antigravity` (personal TOML only; `fixed` or single-model `adaptive` roles) |
| `planning.clarification_gate` | `true` \| `false` | `true` | `B3_CLARIFICATION_GATE` | `clarification-gate.md` |
| `planning.understanding_threshold` | Integer `1..=100` | `96` | `B3_UNDERSTANDING_THRESHOLD` | `clarification-gate.md` |
| `parallel.max_concurrency` | `"auto"` (clamped `4..=16`) or `1..=64` | `"auto"` | `B3_MAX_CONCURRENCY` | `b3 guard check-wave` |
| `parallel.execution_mode` | `"auto"` \| `"sequential"` \| `"isolated"` | `"auto"` | `B3_EXECUTION_MODE` | `b3 guard check-wave` |
| `hooks.enabled` | `true` \| `false` | `true` | `B3_HOOK_MODE` | `b3 hook run/status` (personal/env/CLI only) |
| `hooks.mode` | `"enforce"` \| `"audit"` \| `"off"` | `"enforce"` | `B3_HOOK_MODE` | `b3 hook run/status` (personal/env/CLI only) |
| `context.mode` | `"adaptive"` \| `"native"` | `"adaptive"` | `B3_CONTEXT_MODE` | `b3 guard run-check --packet` / `--resume-packet` |
| `context.packet_max_bytes` | Integer `1024..=32768` | `4096` | — | `b3 guard run-check --packet` / `--resume-packet` |
| `review.bugbot` | `"off"` \| `"auto"` \| `"required"` | `"off"` | — | `b3 guard review-ledger`, optional Bugbot dispatch (fail-closed on unknown values) |
| `review.max_iterations` | Integer `1..=20` | `5` | — | `b3 guard review-ledger` (`XS/S/M` initial cap default) |
| `review.max_loc_per_unit` / `max_files_per_unit` | `100..=50000` / `5..=1000` | `5000` / `100` | — | `b3 guard review-inventory` |
| `review.sizing.{xs,s,m,l,xl}_max_{loc,files}` | Positive monotonic ints | `100/3, 300/8, 800/20, 1999/49, 5000/100` | — | `b3 guard diff-scope` |

Environment & runtime state variables (for **CI/tests and ephemeral cloud containers** such as Codex Cloud and Antigravity Remote Agents): `B3_HOME` locates the canonical harness checkout (`B3_HOME` env → `.b3/home` → host global fallback → current repo); `B3_CONFIG_PERSONAL` overrides `~/.b3/config.toml`; and `B3_SKIP_CONFIG_INIT=1` skips auto-creating `~/.b3/config.toml` during `b3 install` / `b3 sync` (ideal for Setup Scripts and stateless CI/sandbox containers). Runtime state lives exclusively under `~/.b3/state/<repo-key>/`, with `B3_STATE_DIR` overriding the state root (e.g., `B3_STATE_DIR=/tmp/b3-state` in ephemeral containers or CI test harnesses): mutable per-worktree ownership lives in `current/<wt-key>`, `new-run` and `resolve-run --set-current` refuse to replace the current run while active dispatches remain, `resolve-run --run-id <id> --set-current` rejects runs active in another live worktree and reclaims stale pointers for removed worktrees, and `.state.lock` fails closed on contention. On supported local fixed NTFS Windows storage, new short-lock owners retain a non-inheritable delete-on-close handle at the same legacy name; this permits read inspection, refuses competing write/delete access, and releases the owned object when its process exits. Existing legacy sentinels and unsupported storage remain fail-closed; no automatic reclaim of legacy claims or proof of child-writer termination or protected transaction completion. **Same-session resume vs. cross-session recovery:** preserve `B3_STATE_DIR` across sessions only where host persistence is verified; `b3 guard run-check --resume-packet` validates `repo_common_dir`, `product_root`, `b3_home`, `task_spec_fingerprint`, and ownership before resuming and fails closed on stale sandbox paths. See the [4-tier capability & verification matrix](../adapters/README.md#capability--verification-matrix). **Unsupported Git topologies:** `--separate-git-dir` and custom `[core] worktree` detached layouts fail closed (`STATE_UNSAFE`); `GIT_DIR`/`GIT_COMMON_DIR` env overrides are ignored by the pure-FS resolver (`0` Git subprocesses).

For an existing terminal, quiescent run, the Parent can preserve its native run subtree with the [state-backup custody and quarantine procedure](../research/validation/v2-9-9-t029-state-recovery.md). Keep the independently retained manifest digest and complete archive outside the product and native state roots in a verified private destination. This is not authoritative restoration, automatic activation, or proof of latest review accounting; unresolved historical lineage stays blocked.

**Review capacity:** `b3 guard review-ledger --action init` resolves the initial `max_passes` from an explicit positive `--max-passes` (any size) or the size-specific default: `XS/S/M` uses resolved `review.max_iterations`, `L/XL` uses 12, `XXL` uses `max(24, ceil(2.5 * max(unit_count, 1)) + 2)`. `review.max_iterations` is the standard resolved budget preference, not a runtime count of rounds or reviewer calls. An ordinary update may retain or lower the cap to a positive value, never raise it; configuration changes alone cannot raise an existing cap. The explicit native Adaptive Review Budget transition recalculates the absolute ceiling only for eligible scope growth (`v1`) or progress-aware bounded-reserve mandatory remediation (`mandatory_v2`: `mandatory_floor = spent + mandatory_remaining`, `planning_reserve = ceil(mandatory_remaining * 0.25)`, `proposed_cap = min(2 * scope_default, mandatory_floor + planning_reserve)`, optional `--proposal-sha256` digest pin, no fixed transition-count limit, full anti-oscillation/formatting-only/stagnation guards, backward-compatible replay of archived `mandatory_v1` edges) with native default-cap provenance and unchanged classification policy — never for explicit caps, ambiguous legacy caps, manual pass inflation, oscillation, or noise/formatting-only commits. See the [canonical charge and exhaustion contract](../review-loop/spec.md#ledger-charge-accounting) and [manual capacity planning](../review-loop/hierarchical.md#manual-capacity-planning). Preference values never waive mandatory coverage. Capacity preflight is mandatory for every required ledger at any size, before init, reuse or resume and new charges after drift. Native forecast is optional; use the manual equivalent when unavailable. Before initializing a fresh ledger, candidate binaries supporting `b3 guard review-inventory --capacity-feasibility` expose the hypothetical initial local capacity and minimum obligations in the same inventory (optional `--max-passes` proposes an initial cap; no authorization or write). Use a commit-resolvable base and refresh provisional working-tree observations on drift. RC0 `INFO` means the forecast was emitted, not a gate pass; required shared Bugbot or unresolved configuration (including warnings) yields `UNKNOWN`. For existing ledgers, native reconciliation, capacity-proposal, adapt-capacity, and check emit unified `CapacityDiagnostics` (`reviewed_applicable`, `invalidated_count`, `mandatory_remaining`, `mandatory_floor`, `planning_reserve`, `remediation_ceiling`, `mandatory_transitions_used`, `remaining_after_mandatory`, `capacity_origin`, `headroom_status`, `progress_reason`, `available_action`) governing actual spent charges and obligations. Older binaries retain manual planning.

#### Worktree reuse

Parent-only, on demand for Ship and Research Ship; use the current compatible native binary. Every lifecycle mutation (release, reuse, recover) requires a clean live worktree. Do not run older binaries concurrently against the same state; a binary lacking the lifecycle guard MUST NOT mutate managed state. Do not edit pointers/transition records manually, delete run directories, or automatically checkout branches. The lifecycle does not change Git branches, reset files, make historical evidence fresh, or remove caches, dependencies or build outputs.

1. Before a new invocation or resume, run `b3 guard worktree-lifecycle --namespace <ship|research-ship> --action status` in the actual worktree. Inspect both namespaces, live branch/HEAD, dirty state, current run/token, saved branch, idle status and pending transitions. A status observation is not an authorization; mutation rechecks it. Status-only or no clear work item is read-only: no allocate/adopt or other mutation. `transition=PREPARED` blocks normal resume and writes; inspect the transition and use only an explicit validated retry or recovery. Investigate blockers, active or abandoned claims/dispatches and ambiguous owners before any transition.
2. On the same branch, unfinished runs are resumed (explicit ID when necessary) via normal `run-check` and `resolve-run --set-current` only after checkpoint, ownership and freshness checks; wrong-branch resume blocks and leaves state unchanged. Do not replace unfinished work implicitly. An owner-free first allocation on an authorized dirty worktree may use existing namespace-specific `new-run --slug <slug>` with initial dirty/protected-path recording; this is not permission to replace an owner, and all native checks still apply. Clean owner-free worktrees use lifecycle reuse with run/token both `none`.
3. For a clean idle PASS run, Parent may atomically hand the current pointer to a new run. After the intended branch was switched separately, re-observe status and use:

   ```text
   b3 guard worktree-lifecycle --namespace <ship|research-ship> --action reuse --run-id <current-or-none> --expected-token <token-or-none> --expected-head <live-sha> --expected-branch <live-branch> --slug <new-slug>
   ```

   Run `resolve-run` for the returned run and initialize its checkpoint/plan. Never assume success on stale identity, dirty state, contention or peer namespace ownership. Re-read status rather than blindly retry. Preserve old plans, progress, receipts and ledgers, and do not treat them as current proof.
4. For incomplete work, reconcile and explicitly decide to release it; preserve its actual historical status. Use `--action release --run-id <current> --expected-token <token> --expected-head <live-sha> --expected-branch <live-branch> --reason <explicit-reconciled-reason>` with the owning namespace. A peer namespace owner must be released explicitly before reuse. Release before switching away from unfinished work when needed; no forced release of active or ambiguous ownership. For A→B→A daily work, reuse a clean idle PASS owner for B, then return to A and re-observe; resume the historical unfinished A only after normal explicit-run checks (release B first if it owns the worktree). For new work on A, allocate a new run rather than overwrite A's historical proof.
5. Interrupted allocation: status may show an `initialization_candidate` and its allocation token. Only for a pristine allocation with matching live identity and no conflicting owner, use `--action recover --run-id <allocation-id> --expected-token <allocation-token> --expected-head <live-sha> --expected-branch <live-branch> --reason <explicit-recovery-reason>`; then initialize its checkpoint. Recovery is not migration, stale-state adoption or recovery of arbitrary progress. If the prior checkpoint or native transition cannot be verified, report BLOCKED and retain evidence.

### 2.2 Canonical Governance Policy (`.b3/policy.toml`)

Top-level keys only (table headers fail `MERGE_BLOCKED: invalid_policy_toml`):

| Root Key | Type / Valid Values | Default | Notes |
| --- | --- | --- | --- |
| `auto_merge` | `"disabled"` \| `"authorized"` | `"disabled"` | Resolved strictly from canonical trunk; unmerged PR edits block (`policy_modified_in_pr`). |
| `auto_merge_max_risk` | `"LOW"` \| `"MEDIUM"` \| `"HIGH"` \| `"CRITICAL"` | `"LOW"` | Maximum risk tier eligible for auto-merge (`max(ledger_risk, live_risk) <= auto_merge_max_risk`). |
| `protected_paths` | Array of repo-relative literal paths | `[]` | `.b3/policy.toml` is always protected. |
| `allow_protected_paths` | `true` \| `false` | `false` | Permits edits to configured `protected_paths` only (never policy files). |
| `allowed_target_branches` | Array of branch names / `*` globs | `["main"]` | Eligible merge target branches. |
| `require_ci` / `require_review` | `true` \| `false` | `true` / `true` | Mandatory checks and independent review enforcement. |

---

## 3. Adaptive Model and Reasoning Effort Routing

```mermaid
flowchart TD
    In["b3 config get --route <role> --complexity C --risk R --host H"] --> Mode{"models.routing?"}
    Mode -->|native| Inherit["Host selects model and effort"]
    Mode -->|fixed| First["First role entry"]
    Mode -->|adaptive| Band["Select by role and complexity, with HIGH/CRITICAL using the high band"]
    First --> Esc["Advance within role pool for qualifying escalation"]
    Band --> Esc
    Esc --> Avail{"Requested model available?"}
    Avail -->|No| Fb["Try next entry or native fallback"]
    Avail -->|Yes| Req["Resolve final entry's model and optional effort"]
    Fb --> Req
    Req --> Dispatch["Apply supported native arguments"]
    Inherit --> Evidence["Record each confirmed value, INHERITED, or UNKNOWN"]
    Dispatch --> Evidence
```

Bounded escalation (`evaluate_escalation`) allows escalation **only** for reasoning/risk triggers (`repeated_reasoning_failure`, `design_contradiction`, `systemic_review_finding`, `complexity_increase`, `risk_increase`, `hypotheses_exhausted`) up to `models.max_escalations` when the role pool has `> 1` entry. Non-reasoning triggers (`ordinary_test_failure`, `missing_dependency`, `environment_setup`, `flaky_infra`, `network_failure`, `baseline_failure`) never escalate. Only a distinct available model or effort consumes escalation budget. Identical routes are skipped, and an eligible escalation that exhausts its options keeps the last distinct route and reports `escalation_exhausted`. A caller-supplied `--escalations` count tracks budget already used.

Tier effort applies when a role selects a named tier, including a tier whose model is `"auto"`. Direct model IDs, literal `"auto"` role entries, and native fallback leave effort to the host. A configured `"inherit"` clears effort from a lower-priority layer. Without an explicit effort for a chosen model, the host can use that model's default. Invalid values leave the previous valid layer in effect and appear in route `config_warnings`.

Route JSON exposes `requested_model`, optional `requested_reasoning_effort`, and separate `actual_model` / `actual_reasoning_effort`. `INHERITED` means B3 left that selection to the host. `UNKNOWN` means the effective value has no confirmation, including effort encoded in an opaque host variant. Supply `--confirmed-model` and `--confirmed-reasoning-effort` only from evidence for the same dispatch. HIGH/CRITICAL routes warn when a requested model or effort lacks matching confirmation. Resolve these warnings and any other missing mandatory capability before relying on the result. See the [native dispatch mapping](../adapters/README.md#native-model-and-reasoning-dispatch).

**Invocation-level `--inherit`:** Passing `--inherit` to any B3 command (and to `b3 config get --route ... --inherit`) overrides TOML model routing, tier mapping, role pools, fallback, and automatic escalation for that invocation—and enforces persisted inheritance for resumed runs **only** when the caller explicitly passes the matching `--run-id <id> --namespace <ship|research-ship>` whose worktree `progress.md` records `invocation_inherit: true` (non-terminal; preventing cross-session/cross-namespace leakage in shared worktrees)—without adding a fourth persistent routing mode, TOML key, or env var, and without modifying config or shared agent files. Calling `b3 config get --route` without `--inherit` and without a matching `(--run-id, --namespace)` always preserves normal TOML routing. It returns `selected_tier: "inherited"`, `requested_model: "inherit"`, `requested_reasoning_effort: null`, `dispatch_overrides: {}` on `codex`/`claude_code` (`{"model": "inherit"}` on `cursor`/`antigravity`), `selection_reason: "invocation=inherit"` (or `"invocation=inherit;ns=<ns>;run=<id>"` when enforced from matching run context), `escalation_count: 0`, inspects on-disk generated agent files (`cursor`/`antigravity`/`claude_code`), personal config (`cursor`/`antigravity`), and `CLAUDE_CODE_EFFORT_LEVEL` (`claude_code`), and emits `CAPABILITY_WARNING` with `actual_model: "UNKNOWN"` / `actual_reasoning_effort: "UNKNOWN"` (unless confirmed via `--confirmed-*`) when inheritance is unverified or conflicted—never silently substituting another model.

---

## 4. `b3 config` CLI & Examples

```text
b3 config show [--sources] [--json] [--repo-root <dir>] [--user-home <dir>] [--override KEY=VALUE ...]
b3 config get <key> [--sources] [--json] [--repo-root <dir>] [--user-home <dir>] [--override KEY=VALUE ...]
b3 config get --route <role> [--complexity <low|medium|high>] [--risk <LOW|MEDIUM|HIGH|CRITICAL>] [--host <host>] [--escalations <n>] [--trigger <trigger>] [--available-models <csv>] [--confirmed-model <id>] [--confirmed-reasoning-effort <effort>] [--run-id <id> --namespace <ship|research-ship>] [--inherit] [--json]
b3 config set <key> <val> [--scope personal|project] [--dry-run] [--repo-root <dir>] [--user-home <dir>]
b3 config validate [--json] [--repo-root <dir>] [--user-home <dir>]
b3 config init [--scope personal|project] [--force] [--dry-run] [--repo-root <dir>] [--user-home <dir>]
```

### Configuration mutation locks and read-only projects

`b3 config set` serializes cooperating B3 writers with exclusive locks in the canonical directories of both applicable configuration layers. Cross-layer validation and publication share one ordered transaction. Consequently, a personal or project mutation may require write access to the opposite layer's directory; if that directory is absent, its parent may need to be writable even when the destination configuration itself is writable.

On `CONFIG_FAIL`, use the reported directory or lock path to identify the blocked layer. A permission failure is not evidence that a dependency is absent; B3 rejects the mutation rather than bypassing validation. `--dry-run` is read-only: it does not acquire mutation locks or guarantee a subsequent write will succeed. For an intentionally global personal-only change, run from a non-repository directory; that change is not validated against a particular project's configuration.

Wait for active writers when a configuration lock is held. For an abandoned marker, independently establish that no B3 writer remains and inspect the target for incomplete writes before manual recovery. Never remove a live or unverified lock; there is no automatic stale-lock removal. Under a concurrent handoff, a temporary validation-only directory can conservatively remain empty after the waiting writer finishes; this is not a stale lock, and B3 does not delete directories created by other writers. A positively plain, empty nested .b3 directory does not override the configuration of a distinct verified enclosing Git repository during implicit configuration discovery. Explicit roots, nonempty markers (including lock-only directories), and ambiguous or unsafe paths retain their existing behavior.

```toml
# Example ~/.b3/config.toml or <project>/.b3/config.toml (Git-ignored)
[models]
routing = "adaptive"
auto_escalate = true
max_escalations = 1

[models.tiers]
economy = "model-fast-l1"
balanced = "model-std-l2"
advanced = "model-deep-l3"

[models.roles]
main = ["balanced", "advanced"]
implementation = ["economy", "balanced", "advanced"]
security_reviewer = ["advanced"]

[planning]
clarification_gate = false
understanding_threshold = 90

[context]
mode = "adaptive"        # "adaptive" | "native" (env: B3_CONTEXT_MODE)
packet_max_bytes = 4096  # 1024..=32768 (soft budget; required fields preserved)
```

### Host and project examples

Place these snippets in personal `~/.b3/config.toml` or a project's Git-ignored `.b3/config.toml`. Use model IDs available in the active host. See the [adapter notes](../adapters/README.md#native-model-and-reasoning-dispatch) for live smoke coverage and remaining evidence gaps.

**Codex Desktop or CLI.** The same model can serve the balanced and advanced tiers with different effort.

```toml
[models.hosts.codex]
economy = "gpt-6.1-terra"
balanced = "gpt-6.2-sol"
advanced = "gpt-6.2-sol"

[models.hosts.codex.reasoning]
economy = "medium"
balanced = "medium"
advanced = "high"
```

**Cursor.** Use the exact identifier shown by the host, including variant parameters.

```toml
[models.hosts.cursor]
economy = "auto"
balanced = "claude-opus-5"
advanced = "claude-opus-5[effort=high]"
```

**Claude Code.** Choose effort levels supported by the selected Claude model and installed client.

```toml
[models.hosts.claude_code]
economy = "haiku"
balanced = "sonnet"
advanced = "sonnet"

[models.hosts.claude_code.reasoning]
balanced = "medium"
advanced = "high"
```

**Antigravity.** Configure native subagent model tiers. In personal config, a role with one configured entry can use the adapter's static agent materialization.

```toml
[models.hosts.antigravity]
economy = "flash"
balanced = "auto"
advanced = "pro"

[models.hosts.antigravity.roles]
security_reviewer = ["advanced"]
```

**Research-heavy Codex project.** Add this to the project's configuration alongside the personal Codex model tiers to strengthen research.

```toml
[models.hosts.codex.roles]
research = ["balanced", "advanced"]

[models.hosts.codex.reasoning]
advanced = "xhigh"
```

**Daily Codex engineering.** Use inexpensive defaults for routine roles and reserve the advanced entry for hard or high-risk work.

```toml
[models.hosts.codex]
economy = "gpt-6.1-terra"
balanced = "gpt-6.2-sol"
advanced = "gpt-6.2-sol"

[models.hosts.codex.roles]
implementation = ["economy", "balanced", "advanced"]
fixer = ["economy", "balanced", "advanced"]
security_reviewer = ["advanced"]

[models.hosts.codex.reasoning]
economy = "medium"
balanced = "medium"
advanced = "high"
```

Preview without launching a worker:

```text
b3 config get --route implementation --complexity medium --risk LOW --host codex --json
```

## Related Docs

- Precedence authority stack: [`precedence.md`](precedence.md)
- Ship & Review visual guide: [`ship-and-review-guide.md`](ship-and-review-guide.md)
- Native event hooks: [`hooks.md`](hooks.md)
- Architecture & deterministic CLI boundary: [`architecture.md`](architecture.md)
- Host adapters, cloud setup & capability matrix: [`../adapters/README.md`](../adapters/README.md)
