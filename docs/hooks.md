# Native Guard Event Hooks (`b3 hook`)

> [!NOTE]
> Human-facing architecture, classification, authority/env matrices, verification status, and security model (`0 B` runtime LLM tokens). The compact runtime contract lives in [`../workflows/references/hook-integration.md`](../workflows/references/hook-integration.md). Local Git CLI hooks are `LIVE_CLI_VERIFIED`; live IDE runtime execution across **Cursor**, **Claude Code**, **Codex**, and **Antigravity** remains **`NOT_VERIFIED`**.

`b3 hook` connects host lifecycle events and local Git hooks directly to B3's canonical deterministic Rust Guard (`src/guard/*`) with **`0` LLM tokens**, **no background daemon**, and **no duplicate guard engine**.

---

## 1. Architecture & Execution Flow

### Diagram A — Four-Layer Ownership & Hook Boundary

```mermaid
flowchart TB
    subgraph AI["1. AI Intelligence Layer (Host-Executed Workflows & Rules)"]
        ai_plan["Planning & 96% Requirement Clarification Gate (workflows/references/clarification-gate.md)"]
        ai_work["Workflows & Review: /b3-ship, /b3-research-ship, /b3-review-loop, agents/*"]
    end

    subgraph HOOK["2. Hook Integration Layer (b3 hook CLI — Zero Daemon, Zero LLM)"]
        hk_cfg["Opt-In Config: ~/.b3/config.toml, B3_HOOK_MODE, CLI --mode (enforce | audit | off)"]
        hk_disp["b3 hook dispatcher (early mode resolution, B3_HOOK_ACTIVE=1 recursion guard)"]
    end

    subgraph GUARD["3. Canonical Rust Guard (src/guard/* — Single Source of Truth)"]
        g_t0["Tier 0 In-Process Checks (0 Git subprocesses, p95 < 10 ms)"]
        g_t1["Tier 1 Operation-Boundary Guards (precommit::run_for_hook, merge_policy 3-state authority, verify)"]
        g_t2["Tier 2 Workflow-Only Guards (verify-run, wave, worktree, inventory, ledger, symbol)"]
    end

    subgraph HOSTS["4. Host Adapters & Local Git"]
        h_ide["IDE Hooks: Cursor (.cursor/hooks.json), Claude (.claude/settings.json), Codex (.codex/hooks.json), Antigravity (.agents/hooks.json)"]
        h_git["Local Git Hooks: shim v3 (pre-commit, pre-push lossless stream/spool, pre-merge-commit + .b3-user chain)"]
    end

    ai_plan -.->|"Strictly AI-only (never in Rust/hooks)"| ai_work
    ai_work -->|"Mandatory Tier 2 + boundary checks (never bypassed by hooks.mode: off)"| GUARD
    h_ide -->|"Tool/session events (opt-in)"| hk_disp
    h_git -->|"Commit/push/merge events (opt-in)"| hk_disp
    hk_cfg --> hk_disp
    hk_disp -->|"Delegates (never duplicates logic or spawns subagents)"| g_t0
    hk_disp -->|"Delegates"| g_t1
    g_t0 -->|"Allow / Deny / Advisory JSON or exit code"| hk_disp
    g_t1 -->|"Allow / Deny / Advisory + B3_VERIFY_RECEIPT reuse"| hk_disp
    hk_disp --> HOSTS
```

### Diagram B — Guard-to-Event & Tier 0 / Tier 1 / Tier 2 Flow

```mermaid
flowchart TD
    Ev["Host or Git Event Arrives"] --> Rec{"B3_HOOK_ACTIVE == 1?"}
    Rec -->|"Yes (prevent re-entry loop)"| AllowFast["Exit 0 (Allow / No-Op)"]
    Rec -->|"No"| Mode{"Early Mode Resolution (CLI/Env > ~/.b3/config.toml > enforce)"}

    Mode -->|"disabled / off (even before payload parse)"| AllowFast
    Mode -->|"audit or enforce"| Parse["Bounded <=1 MiB Stdin + Host Payload Parse (audit stays non-blocking on bad input)"]
    Parse --> Tier{"Event Classification"}

    Tier -->|"Tier 0 (<10 ms, 0 Git calls): BeforeFileWrite / BeforeCommand"| T0["Pure-FS repo & linked-worktree containment, test_secret_path, test_checkpoint_path, symlinks/junctions, worker paths, provider-neutral Git lexical checks"]
    Tier -->|"Tier 1 (Operation Boundary): BeforeCommit / BeforePush / BeforeMerge"| T1B["BeforeCommit -> precommit::run_for_hook (staged=WT, secrets, checkpoints, B3_VERIFY_RECEIPT)\nBeforePush/BeforeMerge -> merge_policy 3-state authority + staged merge index"]
    Tier -->|"Tier 1 (Advisory): AfterFileWrite / BeforeCompact / Stop / SubagentStop"| T1A["AfterFileWrite -> B3_VERIFY_RECEIPT staleness advisory\nBeforeCompact (Claude PreCompact only) -> read-only advisory (run-check --resume-packet)\nCompletion -> advisory / no-op on continuation_active"]
    Tier -->|"Tier 2 (Heavy / Multi-File)"| T2["WORKFLOW_ONLY: verify-run, review-inventory, review-ledger, symbol-check, check-wave, check-worktree, snapshot"]

    T0 --> Verdict{"Violations?"}
    T1B --> Verdict
    T1A -->|"Advisory only"| EmitAdv["Emit structured warning + Exit 0"]

    Verdict -->|"Clean"| AllowClean["Exit 0 (Allow)"]
    Verdict -->|"Violation + mode=audit"| EmitAudit["Log/surface finding + Exit 0 (Audit Allow)"]
    Verdict -->|"Violation + mode=enforce"| BlockOp["Deny / Exit non-zero with redacted reason"]
```

---

## 2. Guard Classification, Consolidation & Policy Authority

### Guard Module Classification (`src/guard/*` — `20` modules)

| Guard Module | Protected Operation | Subprocess / Cost Profile | Classification | Remaining Workflow-Only Checks |
| --- | --- | --- | --- | --- |
| `precommit` | `git commit` via `run_for_hook` (active shared-WT dispatch barrier, `GIT_*` override validation, mid-op state, staged index, `staged == WT`, secret/checkpoint exclusion, receipt) | `2` baseline Git calls (`+1` when `GIT_*` env overrides are set, `+1` when `.b3/*` paths are staged) + staged=WT & variable `verify_check` calls when `B3_VERIFY_RECEIPT` is bound | `EVENT_BLOCKING` (`BeforeCommit`) | Workflow `--allowed-paths` & `--expected-cmd` binding |
| `merge_policy` | `git push` / `pre-merge-commit` via canonical helpers + 3-state authority (`EstablishedPolicy`, `LocalAbsentOnly`, `UnknownRemoteAuthority`) | `0` network calls; `3` local Git calls on empty `pre-push`, typically `4–17` for single-ref updates, scaling with ref count and fallback remotes | `EVENT_BLOCKING` / `EVENT_ADVISORY` | Server PR verification (`gh pr` API), `--post-merge` ancestry & release approval |
| `verify`, `test_proof` | `verify_run` executes test/build + required-case proof (`test_proof`); `verify_check` validates `b3-verify-v1` tree fingerprint | `verify_run`: arbitrary build/test; `verify_check`: bounded Git + SHA-256 | `verify_check`: `EVENT_BLOCKING` / `EVENT_ADVISORY`; `verify_run`: `WORKFLOW_ONLY` | Executing test/build suites (`verify-run`), baseline attribution |
| `mechanical`, `scope`, `freshness`, `wave`, `worktree`, `inventory`, `ledger`, `symbol`, `snapshot`, `plan`, `evidence` | Diff safety sweep, sizing, drift, wave partitioning, linked worktrees, L0–L4 review, symbol scan, snapshots, plan readiness, provenance | Medium–high (diff/repo/build-scoped checks) | `WORKFLOW_ONLY` (Tier 2) | Full multi-file & wave-level workflow gates |
| `fingerprint`, `runs`, `cache`, `paths`, `packets` | Scope/contract fingerprint, run/dispatch state, `b3-context-v1` freshness, leaf path/state contracts (`paths`), context/resume packets (`packets`) | Negligible–low (`0–8` Git/FS ops) | `ON_DEMAND` | Run lifecycle, packet rendering, & context-cache checks |

**`WORKFLOW_ONLY` Boundary for Heavy Static Analysis:** Project-native heavy linters, SAST scanners, dead-code analyzers, and complexity checks run strictly `WORKFLOW_ONLY` inside Tier 2 workflow execution ([`../workflows/references/static-analysis.md`](../workflows/references/static-analysis.md)) — never inside Tier 0 (`p95 < 10 ms`, `0` Git calls) or Tier 1 fast commit/push hooks. Edits to project lint, formatter, type-checker, and dead-code configs still invalidate `b3-verify-v1` receipts as `VERIFY_STALE` via `verify_check` during `BeforeCommit` when `B3_VERIFY_RECEIPT` is bound.

### Policy Authority & Trust Boundaries (`merge_policy::check_git_hook_operation`)

Local Git hooks never treat missing local tracking refs as proof of remote policy absence and never issue extra network calls during normal feature pushes:

1. **`EstablishedPolicy`:** Triggered when the remote's tracking trunk (`refs/remotes/<rem>/*` via `HEAD`, `main`/`master`, or unique policy blob), an already-fetched `remote_oid`, local `HEAD`/candidate commits, staged merge index, or working-tree `.b3/policy.toml` establishes governance. Blocks policy tampering/deletions (including orphan drops), protected paths, governed branch deletion, stale/unfetched target `remote_oid`, direct push when `auto_merge != "authorized"`, and octopus merges onto governed branches.
2. **`LocalAbsentOnly`:** Triggered when destination URLs match fetch URL and remote tracking trunk exists locally with no policy found locally. Still blocks pushes to trunk when `remote_oid` is non-zero and unfetched or mismatched against local tracking trunk (catching remotely added policy after the last `git fetch`).
3. **`UnknownRemoteAuthority(reason)`:** Triggered on direct URL pushes (`direct_url_push`), mismatched fetch vs push URLs (`push_url_differs_from_fetch_url`), empty `git remote` tracking cache (`missing_remote_tracking_refs`), or unset `<remote>/HEAD` without `main`/`master`/unique policy (`unconfigured_remote_head`). Blocks `main`/`master` deletion or pushes to existing remote `main`/`master`; emits non-blocking `HOOK_ADVISORY` on feature branch pushes and defers authoritative remote checks to `b3 guard merge-policy-check`.
4. **`pre-merge-commit` Scope:** Validates `HEAD`, every `MERGE_HEAD` parent (including multi-parent merges), AND the **actual staged merge result** (`git ls-files --stage` + `git diff --cached <trunk.sha>`). **Explicit non-coverage:** fast-forward merges (`git merge --ff-only` / ff default) never fire `pre-merge-commit`; conflicted merges resolved and finalized with `git commit` run `pre-commit` rather than `pre-merge-commit`; `git rebase`, `git cherry-pick`, `--no-verify`, and server-side PR merges are outside `pre-merge-commit`.

---

## 3. Host Capability & 8-Status Runtime Verification Matrix

### Host Protocol & Capability Summary

| Host / Runtime | Events & Config Path | Blocking vs Advisory | Adapter & Response Protocol |
| --- | --- | --- | --- |
| **Cursor** | `preToolUse`, `beforeShellExecution`, `afterFileEdit`, `subagentStop`, `stop` (`[~/.cursor \| .cursor]/hooks.json`; compaction `Unsupported`) | `NATIVE_BLOCKING` + `NATIVE_ADVISORY` | Stdin JSON; stdout `{"permission":"allow\|deny",...}` + exit `0`/`2` |
| **Claude Code** | `PreToolUse`, `PostToolUse`, `PreCompact` (`EventKind::BeforeCompact`), `SubagentStop`, `Stop` (`[~/.claude \| .claude]/settings.json`) | `NATIVE_BLOCKING` (`PreToolUse`) + `NATIVE_ADVISORY` (`PostToolUse`, `PreCompact`, `Stop`) | Stdin JSON; exit `0` allow, exit `2` blocking stderr; `PreCompact` emits read-only `HOOK_ADVISORY` pointing to `run-check --resume-packet` |
| **Codex** | `PreToolUse` (`apply_patch\|Write\|Edit\|Bash\|shell`), `PostToolUse`, `Stop` (`[~/.codex \| .codex]/hooks.json`, top-level `"hooks"` wrapper; compaction `Unsupported`) | `NATIVE_BLOCKING` (`PreToolUse`) + `NATIVE_ADVISORY` | Stdin JSON; exit `0` allow, exit `2` blocking stderr (requires `/hooks` trust) |
| **Antigravity** | Grouped `PreToolUse`/`PostToolUse` + flat `Stop` (`b3-native-guard` key in `.agents/hooks.json` or `~/.gemini/config/hooks.json`; compaction `Unsupported`) | `NATIVE_BLOCKING` (`PreToolUse`) + `NATIVE_ADVISORY` (`PostToolUse`, `Stop`) | Strips `CORTEX_STEP_TYPE_*`; stdout `{"decision":"allow\|deny\|continue","reason":"..."}` + exit `0` |
| **Git (Local)** | `pre-commit`, `pre-push`, `pre-merge-commit` (`core.hooksPath` or `<git-common-dir>/hooks/`; compaction `Unsupported`) | `NATIVE_BLOCKING` / `EVENT_ADVISORY` (`precommit` / `merge_policy`) | Shim `v3`: `</dev/null` on commit/merge; lossless stream (or `mktemp` `O_EXCL` temp file when chained) on `pre-push`; preserves `.b3-user` perms |

### `b3 hook status` Capability Matrix & Telemetry Scope

`b3 hook status` reports per-host compaction support and honest runtime telemetry availability (`HOOK_TELEMETRY: runtime_token_telemetry=UNKNOWN(host_owned)` and `HOOK_CAPABILITY: host=<...> before_compact=<...> runtime_token_telemetry=UNKNOWN(host_owned)`):

| Host / Runtime | `before_compact` Capability | `runtime_token_telemetry` | Notes |
| --- | --- | --- | --- |
| **Claude Code** | `PreCompact(advisory_checkpoint)` | `UNKNOWN(host_owned)` | Read-only `EventKind::BeforeCompact` advisory suggesting `b3 guard run-check --resume-packet`; live session execution remains `NOT_VERIFIED`. |
| **Cursor**, **Codex**, **Antigravity**, **Git** | `unsupported` (`EventKind::Unsupported`) | `UNKNOWN(host_owned)` | Compaction hooks are not registered or emitted; host token metering stays host-owned (`UNKNOWN(host_owned)`). |

### 8-Status Host Runtime Verification Matrix

Statuses: `LIVE_RUNTIME_VERIFIED` · `LIVE_CLI_VERIFIED` · `CONFIG_SCHEMA_VERIFIED` · `PROTOCOL_FIXTURE_VERIFIED` · `UNIT_TEST_ONLY` · `NOT_INSTALLED_IN_ENV` · `UNSUPPORTED_BY_HOST` · `NOT_VERIFIED`.

| Host / Runtime | Current Evidence Status | What Was Executed | Live Reproduction Commands (Per Host) |
| --- | --- | --- | --- |
| **Git (Local `git` CLI)** | **`LIVE_CLI_VERIFIED`** | Real `git commit`, `git push` (local bare remotes, multi-remote, pushUrl mismatch, direct URL, stale fetch, non-`main` `trunk`), `git merge`, linked worktrees, lossless `pre-push` stdin, `.b3-user` chaining & perm preservation | `b3 hook install --host git --scope project && b3 hook verify --host git --scope project` → run `git commit` / `git push` |
| **Cursor** | **`CONFIG_SCHEMA_VERIFIED`** + **`PROTOCOL_FIXTURE_VERIFIED`** + **`NOT_VERIFIED`** / **`NOT_INSTALLED_IN_ENV`** | `b3 hook install/verify` JSON roundtrip + stdin/stdout fixture tests; no live IDE loop | `b3 hook install --host cursor --scope project && b3 hook verify --host cursor --scope project` → trigger `.env` write in Cursor Chat |
| **Claude Code** | **`CONFIG_SCHEMA_VERIFIED`** + **`PROTOCOL_FIXTURE_VERIFIED`** + **`NOT_VERIFIED`** / **`NOT_INSTALLED_IN_ENV`** | `settings.json` grouped matcher roundtrip (incl. `PreCompact` -> `EventKind::BeforeCompact` read-only advisory) + exit `0`/`2` fixture tests; no live CLI session | `b3 hook install --host claude --scope project && b3 hook verify --host claude --scope project` → run Claude Code tool call on `.env` |
| **Codex** | **`CONFIG_SCHEMA_VERIFIED`** + **`PROTOCOL_FIXTURE_VERIFIED`** + **`NOT_VERIFIED`** / **`NOT_INSTALLED_IN_ENV`** | `.codex/hooks.json` `"hooks"` wrapper + `apply_patch`/`Bash` fixture tests; no live Codex `/hooks` session | `b3 hook install --host codex --scope project && b3 hook verify --host codex --scope project` → enable `/hooks` in Codex & edit `.env` |
| **Antigravity** | **`CONFIG_SCHEMA_VERIFIED`** + **`PROTOCOL_FIXTURE_VERIFIED`** + **`NOT_VERIFIED`** / **`NOT_INSTALLED_IN_ENV`** | `.agents/hooks.json` `b3-native-guard` flat `Stop` + `CORTEX_STEP_TYPE_*` & `allow\|deny\|continue` fixtures; no live IDE loop | `b3 hook install --host antigravity --scope project && b3 hook verify --host antigravity --scope project` → trigger `write_to_file` on `.env` |

---

## 4. Configuration & 7-Variable Environment Contract Matrix

```bash
b3 hook install --host all --scope project --dry-run
b3 hook install --host <cursor|claude|codex|antigravity|git|all> [--scope <project|global>] [--repo-root <path>]
b3 hook verify  --host <cursor|claude|codex|antigravity|git|all> [--scope <project|global>] [--repo-root <path>]
b3 hook status  [--repo-root <path>] [--user-home <path>]
b3 hook uninstall --host <cursor|claude|codex|antigravity|git|all> [--scope <project|global>] [--repo-root <path>]
```

**Environment Contract Audit (`7` remaining active `B3_*` hook variables):**

| Variable | Producer | Consumer | Status & Binding | Host Propagation & Fallback |
| --- | --- | --- | --- | --- |
| `B3_HOOK_MODE` | User shell / CLI wrapper | `config.rs`, `dispatch.rs` | Optional; overridden by `--mode`; applies session/shell-wide | Env inheritance; invalid values warn and fall back to `config.toml` / `enforce` (**Production-integrated**) |
| `B3_HOOK_ACTIVE` | `dispatch.rs`, Git shim `v3` | `dispatch.rs`, Git shim `v3` | Internal recursion guard (`1`/`true`); shell commands setting `B3_HOOK_ACTIVE=` blocked in Tier 0; never disables direct `b3 guard` | Inherited by child `.b3-user` and internal Git calls; defaults unset (**Production-integrated**) |
| `B3_CONFIG_PERSONAL` | User shell / CI config | `src/config.rs` | Optional override for `~/.b3/config.toml` | Env inheritance; falls back to `<user_home>/.b3/config.toml` (**Optional explicit input**) |
| `B3_WORKER_ALLOWED_PATHS` | Caller / worker wrapper | `dispatch.rs` (`BeforeFileWrite`) | Optional explicit worker CSV; checks normalized relative paths in repo & linked worktrees | **Not auto-propagated by IDE workflows** (`FIXTURE_TESTED_ONLY` / `NOT_VERIFIED` live); omitted = repo-wide containment; workflow `check-wave`/`mechanical-check` stay authoritative |
| `B3_ALLOWED_PATHS` | Caller / workflow shell | `dispatch.rs` (`BeforeCommit`), `precommit::run_for_hook` | Optional commit scope CSV; **never** allowed to whitelist secrets | Env inheritance if explicitly exported; omitted = `HookImplicit` (no CSV round-trip) (**Optional explicit input**) |
| `B3_VERIFY_RECEIPT` | Caller / workflow shell | `dispatch.rs` (`BeforeCommit`/`AfterFileWrite`/`Stop`, `BeforePush`/`BeforeMerge`) | Optional receipt path bound to `HEAD`, staged=WT, and scope | Env inheritance if exported; omitted = skip receipt binding in `BeforeCommit`, `Ok` in advisories (**Optional explicit input**) |
| `B3_LEDGER_PATH` | Caller / workflow shell | `dispatch.rs` (`BeforePush`/`BeforeMerge`) | Optional review ledger path for governed branch `auto_merge=authorized` pushes | Env inheritance if exported; omitted = fail closed (`missing_ledger_path`) when pushing governed `authorized` target (**Optional explicit input**) |

**Zero-Git Tier-0 Mode Resolution:** Hook mode resolution (`CLI --mode` > `B3_HOOK_MODE` > `~/.b3/config.toml` / `B3_CONFIG_PERSONAL` > `enforce`) executes `0` Git subprocesses and ignores project `.b3/config.toml` `[hooks]` consistently across all hosts (`cursor`, `claude`, `codex`, `antigravity`, `git`).

---

## 5. Security Threat Model & Limitations

1. **Tier 0 Command Limits:** `BeforeCommand` is a fast lexical tripwire for Git subcommands (`git push --force`/`-f`, `git reset --hard`, `git commit --no-verify`/`-n`, `git add -A`/`.`/`.b3*`) and `B3_HOOK_ACTIVE=` / `B3_HOOK_MODE=` shell assignments; it cannot resolve shell aliases, `$CMD` indirection, or `eval`.
2. **Untrusted Payloads & Symlinks:** Bounded `<=1 MiB` stdin, strict JSON parsing, `has_control_chars` checks, `resolve_safe_repo_write_path`, and reparse/junction segment guards prevent traversal while keeping `audit`/`off` non-blocking when mode is known.
3. **Local Git Hook & Worker Ownership Limits:** `--no-verify` or `.git/hooks/*` edits bypass local Git hooks, and B3 IDE workflows do not automatically inject `B3_WORKER_ALLOWED_PATHS` across IDE subagent runtimes. Server-side branch protection, required CI, and mandatory workflow `b3 guard` gates remain authoritative.
