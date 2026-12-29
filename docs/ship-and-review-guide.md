# Ship & Review Visual Guide

Visual architecture, execution flow, and context-optimization reference for adaptive dispatch, `/b3-ship`, `/b3-review-loop`, standalone `/b3-review`, the shared merge-policy gate, and checkpoints (the full Phases A–K `/b3-research-ship` procedure lives in [`../workflows/research-ship.md`](../workflows/research-ship.md)).

> [!NOTE]
> This guide is human-facing documentation (`0` runtime LLM tokens). Canonical agent procedures stay in [`../workflows/ship.md`](../workflows/ship.md), [`../workflows/research-ship.md`](../workflows/research-ship.md), [`../workflows/references/dispatch-naming.md`](../workflows/references/dispatch-naming.md), [`../review-loop/strategy.md`](../review-loop/strategy.md), and [`../skills/engineering/code-review/SKILL.md`](../skills/engineering/code-review/SKILL.md).

---

## Diagram C — Adaptive Dispatch Decision Tree

**Task Size** and **Risk Level** are independent dimensions ([`../workflows/references/dispatch-naming.md`](../workflows/references/dispatch-naming.md), [`../review-loop/strategy.md`](../review-loop/strategy.md)): size and dependencies govern execution strategy and partitioning, while risk independently governs verification and specialist review depth.

L0 Direct, L1 Guided, L2 Coordinated, L3 Critical describe compositions of existing execution gates (guidance depth, model/effort, risk, ownership and isolation), not new runtime enums or hierarchical review L0-L4. A small risky edit can require deeper gates; the labels grant no permission or waiver.

```mermaid
flowchart TD
    Intake["Task Intake (Scope / Unit Readiness)"] --> SizeAxis["Independent Dimension 1: Task Size (XS | S | M | L | XL | XXL)"]
    Intake --> RiskAxis["Independent Dimension 2: Risk Level (LOW | MEDIUM | HIGH | CRITICAL - never inferred from LOC alone)"]

    SizeAxis --> FastCheck{"Eligible under the shared model-and-effort fast-path?"}
    FastCheck -->|"Yes"| InlineMain["Inline on main (no subagent / no DAG overhead)"]
    FastCheck -->|"No"| DepAnal{"2+ ready units?"}
    DepAnal -->|"No (1 ready unit)"| SeqMode["SEQUENTIAL (single b3-impl-t00N or serialized chain)"]
    DepAnal -->|"Yes"| WavePart["Dependency & Ownership Analysis: b3 guard check-wave --partition"]

    WavePart -->|"WAVE_BASE_MISMATCH"| BaseBlocked["BLOCKED (fail closed on base SHA drift)"]
    WavePart -->|"Read-only units (TaskId=none / [])"| SharedRO["SHARED_READ_ONLY (parallel read-only analysis / review)"]
    WavePart -->|"Disjoint writes + safe build/test"| SharedDW["SHARED_DISJOINT_WRITES (parallel disjoint edits, Parent integrates)"]
    WavePart -->|"High-risk / build side-effects / incremental commit throughput"| IsoW["ISOLATED_WRITES (check-worktree --require-isolated)"]
    WavePart -->|"Write/RW/dirty conflict, missing isolation, or malformed"| SeqMode

    InlineMain --> RiskGate["Downstream Risk-Based Verification & Independent Review"]
    SharedRO --> RiskGate
    SharedDW --> RiskGate
    IsoW --> RiskGate
    SeqMode --> RiskGate
    RiskAxis -->|"Governs review & verification depth independently of Size"| RiskGate

    RiskGate -->|"LOW"| RiskLow["LOW: 0-tok checks + 1 fresh b3-reviewer"]
    RiskGate -->|"MEDIUM"| RiskMed["MEDIUM: b3-reviewer + triggered specialist"]
    RiskGate -->|"HIGH"| RiskHigh["HIGH: b3-reviewer + specialists + contract/dep review"]
    RiskGate -->|"CRITICAL"| RiskCrit["CRITICAL: deep review + mandatory specialists (no waiver) + cross-boundary verify-run"]
```

---

## 1. `/b3-ship` End-to-End Lifecycle (4-Mode Waves, Ownership & Merge Gates)

Core 8-step flow: `Preflight → Plan → Scope → Build → Verify → Review → Commit → Finalize` (plus optional provider-neutral merge gate when invoked under `/b3-research-ship` or governed PR workflows).

### Diagram D — Full B3 Ship Lifecycle

```mermaid
flowchart TD
    Entry["Host Entrypoint (1-hop): Cursor / Codex / Claude / Antigravity"] --> Resolve{"Mode?"}
    Resolve -->|"status / --all"| StatusOut["b3 guard list-runs or run-check --include-worktrees (~/.b3/state/<repo-key>/ship)"]
    Resolve -->|"resume / unfinished run"| Resume["Scenario C: ship-resume.md (read-only run-check ancestry/evidence/worktree check before --set-current)"]
    Resolve -->|"New requirement / plan"| NewRun["b3 guard new-run (~/.b3/state/<repo-key>/ship/runs/run_id + current/<wt-key>)"]

    NewRun --> PreFlight["Preflight: record initial_dirty_paths, DirtyDigests, baseline cmds + static analysis discovery (lazy at run_base_sha only on Verify failure; else NOT_RUN(verify_green))"]
    PreFlight --> Plan["Plan (Parent resolves config.toml once, field-level precedence; heuristic clarification-gate.md ~96%): Invariants, AC1..ACn, Shared Contracts + b3 guard plan-check"]
    Plan --> ReadyCheck["Select Ready Tasks (pending + all depends_on completed; hold A + dependents B,C,D while continuing independent E / SHARED_READ_ONLY F)"]
    Resume --> ReadyCheck

    ReadyCheck --> Scope["Scope (JIT per task): Context Packet + optional detailed matrices + Readiness Gate"]
    Scope --> PreReview{"depth == detailed?"}
    PreReview -->|"Yes"| DesignRev["Pre-code Review (design-only, SHARED_READ_ONLY): architecture + security"]
    DesignRev -->|"CONFIRMED flaw (reset draft -> re-gate)"| Scope
    DesignRev -->|"Clean"| WaveCheck
    PreReview -->|"No (inline / notes)"| WaveCheck

    WaveCheck{"Dispatch path?"}
    WaveCheck -->|"Shared model-and-effort fast-path applies"| InlineTask["Fast-path: Inline on main (no subagent)"]
    WaveCheck -->|"1 task, fast-path does not apply"| SeqImpl["Mode 4: SEQUENTIAL (1 b3-impl-t00N; save impl_agent)"]
    WaveCheck -->|"2+ ready tasks"| GuardWave["b3 guard check-wave --partition (--wave-reads, --protected-paths, --check-dirty-scope, --expected-base-sha)"]

    GuardWave -->|"WAVE_BASE_MISMATCH"| BlockedOut["BLOCKED (fail closed)"]
    GuardWave -->|"WAVE_SEQUENTIAL / conflict / malformed"| SeqImpl
    GuardWave -->|"WAVE_OK / WAVE_PARTITIONED (wave N PARALLEL)"| IsoMode{"Select Isolation Mode"}
    IsoMode -->|"none / [] readers"| ReadWave["Mode 1: SHARED_READ_ONLY (parallel read-only workers)"]
    IsoMode -->|"Disjoint low-risk writes"| SharedWave["Mode 2: SHARED_DISJOINT_WRITES (parallel disjoint writers)"]
    IsoMode -->|"High-risk / colliding side-effects"| IsoWave["Mode 3: ISOLATED_WRITES (check-worktree --require-isolated --peer-roots)"]

    ReadWave --> Hub["Single-Writer Parent Hub: consolidate worker uncertainties (no worker rubric reload), release clarified dependents immediately, integrate wave"]
    SharedWave --> Hub
    IsoWave --> Hub
    InlineTask --> TaskVerify["Adaptive Verify (REUSE | LOCAL | BATCH | FULL): scoped safe auto-fix -> b3 guard verify-run (--reuse-from / --scope; workers report pending_shared_checks; Parent runs BATCH/FULL)"]
    SeqImpl --> TaskVerify
    Hub --> TaskVerify

    TaskVerify --> Mech["0-Token Guard: diff-scope + mechanical-check + symbol-check (refactors)"]
    Mech -->|"Exit 2: safety_hits"| BlockedOut
    Mech -->|"Exit 2: VIOLATION / PARTIAL_ATTRIBUTION / MECHANICAL_FINDINGS / dangling_refs"| FixMech["Fix ownership, scope_creep, leftovers, obsoletes, or confirmed dangling_refs"]
    FixMech --> Mech
    Mech -->|"Exit 0: MECHANICAL_OK / advisory signals"| PostInt{"Parallel code wave?"}
    PostInt -->|"Yes"| CrossInt["Post-integration verify-run + cross-unit review"]
    PostInt -->|"No"| ReviewTier
    CrossInt --> ReviewTier["Review: inline+XS/S+LOW -> 1 b3-reviewer; else review-loop/strategy.md"]

    ReviewTier -->|"Blocking CONFIRMED"| LazySnap["b3 guard snapshot (pre_fix_object) -> Fix -> verify-run -> delta Review"]
    LazySnap --> ReviewTier
    ReviewTier -->|"HIGH/CRITICAL + SINGLE_AGENT_LIMIT"| IncOut["INCOMPLETE (blocks PASS & auto_merge)"]
    ReviewTier -->|"FAIL / STUCK"| FailStuck["FAIL | STUCK"]
    ReviewTier -->|"BLOCKED"| BlockedOut
    ReviewTier -->|"PASS (0 blockers + valid receipt)"| PreCommit["Single-Writer Incremental Commit (earliest safe unit, never while shared-WT peers write): precommit --require-verify-receipt -> 1 git commit -> collapse approach"]

    PreCommit --> MoreTasks{"More ready tasks (recompute deps + check-freshness)?"}
    MoreTasks -->|"Yes"| ReadyCheck
    MoreTasks -->|"No"| FinalCond{"2+ completed tasks OR post-task edits OR final_review_required=true?"}
    FinalCond -->|"Yes"| FinalVer["Finalize: run-check --include-worktrees (check-worktree --health) + e2e ACs + full checks (REUSE via verify-check --relevant-paths ALL --expected-scope full or verify-run --reuse-from) + Cross-Cutting / anti-anchored final review (skip unchanged verified work) + final commit if edited"]
    FinalCond -->|"No (1 task, final_review_required=false, no post-task edits)"| FinalChecksOnly["Finalize: run-check --include-worktrees + e2e ACs + full checks vs baseline_status (skip duplicate review)"]
    FinalVer --> MergeGate{"Governed PR / Research-Ship Gate?"}
    FinalChecksOnly --> MergeGate
    MergeGate -->|"No (standard /b3-ship)"| Outcome["Terminal Outcome: PASS | FAIL | STUCK | INCOMPLETE | BLOCKED"]
    MergeGate -->|"Yes"| PolicyCheck["b3 guard merge-policy-check (PR_READY / LOCAL_ELIGIBLE_ONLY / MERGE_AUTHORIZED / MERGE_BLOCKED / PROVIDER_UNAVAILABLE)"]
    PolicyCheck --> Outcome
```

### Adaptive Static Analysis & Mechanical Offloading

Workflows follow the on-demand `WORKFLOW_ONLY` contract in [`../workflows/references/static-analysis.md`](../workflows/references/static-analysis.md) (never inside `b3 hook` Tier 0/1 fast paths): `REUSE` → `FALLBACK` → authorized `BOOTSTRAP` discovery from manifests/CI, scoped safe auto-fixes before `b3 guard verify-run`, baseline regression attribution against `run_base_sha`, and 4-level dead-code + production-consumer verification alongside `mechanical-check` and `symbol-check`.

### Adaptive `b3-planner` & Pre-Review Implementation Convergence (v2.9.1)

On ambiguous, multi-module, contract, stateful, or `>=HIGH`-risk work (never routine `XS`/`S` `LOW` fast path or already-valid plans), Preflight/Plan can delegate read-only `agents/b3-planner.md` (`spec-only|plan-only|spec+plan`) via the `planning` route while Parent retains clarification, `plan-check`, scheduling, and state ownership. After Build + incremental Verify and **before** independent review, the implementer classifies any remaining gaps via [`implementation-convergence.md`](../skills/engineering/problem-solving/references/implementation-convergence.md) (`MISSING|PARTIAL|CONTRADICTS|UNREQUESTED|UNVERIFIED`) and resolves confirmed in-scope gaps without substituting self-check for independent review.

---

### Research Ship evidence and resume

[Research Ship](../workflows/research-ship.md) advances each unit as its prerequisites become available. Parent records exact shared source identities once. Independent reviewers still verify each claim and record disagreements. An affected unit and its dependents lose eligibility until they have current evidence. Unaffected workers keep their dispatch identity.

```mermaid
flowchart LR
    S["Checked source and provenance"] --> C["Claim analysis"]
    C --> V["Independent claim verification"]
    V --> F["Formalization and authority"]
    F --> G["Optional implementation"]
    F --> H["Final research, engineering and editorial gates"]
    G -->|"Fresh matching checks and review"| H
    D["Changed source or unit contract"] --> I["Revoke affected units and transitive dependents"]
    I -->|"Earliest affected phase"| C
    H --> P["Optional PR and merge eligibility"]
```

The diagram shows dependency and reuse. Resume starts at the earliest phase whose inputs changed, including source retrieval when needed. The [resume contract](../workflows/references/research-ship-resume.md) governs invalidation, worker handoffs and earlier commits.

## 2. Adaptive 4-Mode Wave Partitioning, Ownership Provenance & Merge Gate

Subagent logical aliases are described in [`../workflows/references/dispatch-naming.md`](../workflows/references/dispatch-naming.md) (when the host supports custom spawn names; host-returned IDs remain authoritative). Parent resolves `config.toml` once ([`configuration.md`](configuration.md)), owns all user clarification ([`../workflows/references/clarification-gate.md`](../workflows/references/clarification-gate.md)), partitions ready tasks via `b3 guard check-wave --partition` across `SHARED_READ_ONLY`, `SHARED_DISJOINT_WRITES`, `ISOLATED_WRITES`, and `SEQUENTIAL`, verifies per-worker ownership, and evaluates `merge-policy-check` when governed merge gates apply.

```mermaid
sequenceDiagram
    participant P as Parent Orchestrator
    participant G as b3 guard CLI (0 tok)
    participant W2 as b3-impl-t002 (logical alias)
    participant W3 as b3-impl-t003 (logical alias)
    participant R as Fresh Independent Reviewer

    P->>G: check-wave --partition (--wave-specs, --wave-reads, --protected-paths, --check-dirty-scope, --expected-base-sha)
    G-->>P: WAVE_OK or WAVE_PARTITIONED (wave 1 PARALLEL, adaptive concurrency)
    Note over P,G: Choose SHARED_READ_ONLY, SHARED_DISJOINT_WRITES, or ISOLATED_WRITES (check-worktree --require-isolated --peer-roots)

    par Launch T002
        P->>G: run-dispatch --action record + run-check --packet T002
        P->>W2: Packet (owned paths, verbatim contract, 1L context_hint, assigned LOCAL verify-run)
    and Launch T003
        P->>G: run-dispatch --action record + run-check --packet T003
        P->>W3: Packet (owned paths, verbatim contract, 1L context_hint, assigned LOCAL verify-run)
    end
    Note over P: Persist {RUN_DIR}/dispatches/*.dispatch + impl_agent IDs in progress.md

    W2-->>P: <=25 lines (files_changed, LOCAL receipt, pending_shared_checks, discoveries, change_requests)
    W3-->>P: <=25 lines (files_changed, LOCAL receipt, pending_shared_checks, discoveries, change_requests)
    P->>G: run-check --accept-result + run-dispatch --action exit --host-confirmed

    P->>G: BATCH or REUSE verify-run --reuse-from (skip redundant checks; post-integration verify on parallel code waves)
    G-->>P: VERIFY_PASS or VERIFY_REUSED (b3-verify-v1 receipt; no duplicate worker+parent runs)

    P->>G: diff-scope + mechanical-check (--wave-specs, --worker-changes or --worker-roots, --protected-paths, --dirty-digests)
    G-->>P: exit 0 MECHANICAL_OK (CALLER_ATTRIBUTED / VERIFIED_PER_WORKER, or UNVERIFIED_COMBINED_ONLY for ordinary disjoint wave) vs exit 2 (PARTIAL_ATTRIBUTION / VIOLATION)

    P->>R: Independent review (base_sha, review_files, cross-unit context, active findings only)
    R-->>P: <=25 lines (Verdict: BLOCKING_FINDINGS - R001 in api/orders.ts)

    P->>G: Lazy snapshot (capture pre_fix_object only because blocking findings exist)
    G-->>P: pre_fix_object SHA

    P->>W2: Resume impl_agent_2 with R001 delta only (warm prompt cache)
    W2-->>P: <=20 lines (R001 bug-class sweep + fix applied)

    P->>G: verify-run (updated b3-verify-v1 receipt before guard & precommit)
    G-->>P: VERIFY_PASS (exit 0)

    P->>G: diff-scope --prev-sha pre_fix_object + mechanical-check
    G-->>P: delta_files=api/orders.ts and MECHANICAL_OK

    P->>R: Fresh Reviewer Pass 2 (delta_files + callers + residue)
    R-->>P: <=25 lines (Verdict: NO_BLOCKING_FINDINGS)

    P->>G: precommit --require-verify-receipt (T002 allowed-paths + expected-cmd) then commit T002
    P->>G: precommit --require-verify-receipt (T003 allowed-paths + expected-cmd) then commit T003

    opt Governed PR or /b3-research-ship merge gate
        P->>G: merge-policy-check (trunk .b3/policy.toml, mode=local or optional --pr-number b3 pr verify)
        G-->>P: PR_READY / LOCAL_ELIGIBLE_ONLY / MERGE_AUTHORIZED / MERGE_BLOCKED / PROVIDER_UNAVAILABLE
    end
```

Before an authorized merge, retain the head SHA, base SHA, target and authority ref/SHA. Recheck for drift and bind the merge to the authorized head. After merging, pass that same `--head-sha` to `b3 guard merge-policy-check --post-merge` and require `POST_MERGE_VERIFIED`. See the [provider and local verification steps](../scripts/README.md#merge-authorization-trust-boundary--migration).

---

## 3. `/b3-review-loop` Convergence & 2-Tier Circuit Breaker

[`../review-loop/strategy.md`](../review-loop/strategy.md) is self-sufficient at runtime (skipping `spec.md`, `sizing.md`, and `models.md` on normal runs to avoid loading large reference docs per invocation).

### Diagram E — Review Loop & Hierarchical Review

A ledger is required for L or larger, effective `HIGH` or `CRITICAL` risk, `final_review_required=true`, `bugbot=required` or an existing ledger. These triggers apply even to `NOISE_ONLY`.

- [Check capacity](../review-loop/hierarchical.md#manual-capacity-planning) before creating or resuming a required ledger. Record applicable coverage, specialist evidence and any required independent final review.
- With zero units, record evidence at ledger level and omit `--unit-id`. Benign low-risk noise that requires a ledger solely for Bugbot or continuity adds no extra coverage obligations.
- A complete ledger exactly at its charge limit can pass. An exhausted ledger or one above its limit blocks completion.

```mermaid
flowchart TD
    Start["/b3-review-loop or /b3-ship Review"] --> Scope["Guard (0-Token CLI): diff-scope + mechanical-check + symbol-check (refactors)"]
    Scope -->|"EMPTY_DIFF (exit 2)"| Incomplete["UNKNOWN / INCOMPLETE"]
    Scope -->|"Exit 2: safety_hits"| BlockedGuard["BLOCKED (terminal stop)"]
    Scope -->|"Exit 2: MECHANICAL_FINDINGS / SYMBOL_FINDINGS (dangling_refs)"| FixMech["Fix scope_creep, leftovers, obsoletes, or confirmed dangling_refs"]
    FixMech --> Scope
    Scope -->|"NOISE_ONLY without a ledger trigger"| FastVerify["Verify with verify-run or verify-check"]
    FastVerify -->|"Green"| PassFast["PASS (skip LLM review)"]
    FastVerify -->|"Red"| FailFast["FAIL"]
    FastVerify -->|"Missing or stale evidence"| Incomplete

    Scope -->|"XS / S / M, triggered NOISE_ONLY, or CLEAN_AFTER_FIX delta"| Prep["Initialize or resume the ledger when required"]
    Prep --> RiskRoute{"Route reviewers by risk_level"}
    RiskRoute -->|"LOW"| RevLow["Fresh b3-reviewer (0-tok checks + 1 reviewer)"]
    RiskRoute -->|"MEDIUM"| RevMed["b3-reviewer + triggered specialist"]
    RiskRoute -->|"HIGH"| RevHigh["b3-reviewer + specialists + contract/dep review"]
    RiskRoute -->|"CRITICAL"| RevCrit["Deep review + mandatory specialists (no waiver) + cross-boundary verify-run"]

    RevLow --> Merge["Orchestrator merges & classifies findings (OPEN | FIXED | REJECTED | ACCEPTED | SPECULATIVE | UNKNOWN)"]
    RevMed --> Merge
    RevHigh --> Merge
    RevCrit --> Merge

    Merge --> Gate{"OPEN == 0, VERIFY_VALID and required risk, coverage and Bugbot evidence present?"}
    Gate -->|"HIGH/CRITICAL + SINGLE_AGENT_LIMIT"| SingleLimit["UNKNOWN / INCOMPLETE (blocks PASS & auto_merge)"]
    Gate -->|"Red verify-check / failed check"| FailGate["FAIL"]
    Gate -->|"Missing or stale evidence, or tool failure"| Incomplete
    Gate -->|"Yes, ledger optional and absent"| PassLoop["PASS"]
    Gate -->|"Yes, ledger required"| CheckLedger["Update evidence and run review-ledger --action check"]
    CheckLedger -->|"LEDGER_GATE_PASS"| PassLoop
    CheckLedger -->|"Missing, invalid or stale evidence"| Incomplete
    Gate -->|"No (blocking OPEN > 0)"| Breaker{"2-Tier Circuit Breaker?"}

    Breaker -->|"Tier 1: same finding survives 2 rounds"| ResetSubagent["Tier 1: rewrite brief or spawn fresh b3-fixer (drop impl_agent)"]
    Breaker -->|"Tier 2: same bug_class 2 rounds"| Redesign["Tier 2: design flaw -> stop patching, return to Scope / Design"]
    Breaker -->|"Stagnation or review.max_iterations reached (default 5)"| Stuck["STUCK / INCOMPLETE (or FAIL if blockers remain)"]
    Breaker -->|"Converging"| Snap["b3 guard snapshot (prev_sha) + update state.md"]

    ResetSubagent --> Snap
    Snap --> Fix["Fix: impl_agent or b3-fixer (bug-class sweep; disjoint via check-wave --partition; <=20L) + verify-run"]
    Fix --> LoopBack["Loop to diff-scope --prev-sha prev_sha"]
    LoopBack --> Scope

    Scope -->|"L / XL / XXL"| L0["L0: review-inventory and review-ledger init (resolved initial default charge limits 12 for L/XL and scaled for XXL (see Review capacity below))"]
    L0 -->|"PARTITION_INCOMPLETE (exit 2)"| LBlocked["INCOMPLETE / BLOCKED"]
    L0 -->|"Cohesive units partitioned"| L1{"L1: l1_specialists != none?"}
    L1 -->|"Yes"| L1Run["L1: SHARED_READ_ONLY contracts/arch/security/perf review"]
    L1 -->|"No (record l1_skip_rationale)"| L2
    L1Run --> L2["L2: Bounded per-unit loops (<=3 iter/unit, adaptive concurrency, unit risk specialists, verify-run on HIGH/CRITICAL code, single-writer ledger update)"]
    L2 --> L3["L3: Cross-unit integration review (<=2 iter, SHARED_READ_ONLY + post-integration verify-run after parallel code waves)"]
    L3 --> L4["L4: b3 guard review-ledger --action check"]
    L4 -->|"LEDGER_GATE_PASS + green checks + valid independence"| PassHier["PASS"]
    L4 -->|"HIGH/CRITICAL + SINGLE_AGENT_LIMIT"| SingleLimit
    L4 -->|"Red check"| FailHier["FAIL"]
    L4 -->|"Stale evidence, tamper, open blockers, invalid waiver or exhausted budget"| LBlocked
```

**Review capacity:** The resolved initial default for XXL is `max(24, ceil(2.5 * max(unit_count, 1)) + 2)` (1 unit = 24, 9 units = 25). L/XL defaults to 12; an explicit positive cap at initialization may override the default. On legitimate scope evolution Parent reconciles and follows the [Adaptive Review Budget contract](../review-loop/spec.md#ledger-charge-accounting) in the writer lifecycle; standalone review remains read-only. Capacity is not review acceptance. See [Review capacity](configuration.md) for configuration semantics.

---

## 4. Standalone `/b3-review` — 3-Mode Flow (Local, GitHub PR & Safe Posting)

Standalone `/b3-review` ([`../commands/b3-review.md`](../commands/b3-review.md), [`../skills/engineering/code-review/SKILL.md`](../skills/engineering/code-review/SKILL.md)) routes into 3 explicit modes, renders every chat report and GitHub PR summary with the shared [`../skills/engineering/code-review/references/review-template.md`](../skills/engineering/code-review/references/review-template.md) (`CRITICAL` | `HIGH` | `MEDIUM` | `LOW`), and delegates authorized `--post` publication to [`../skills/engineering/pr-feedback/SKILL.md`](../skills/engineering/pr-feedback/SKILL.md) + `b3 pr` (`0` extra bytes on local reviews).

```mermaid
flowchart TD
    Inv["/b3-review [target]"] --> Mode{"Target Mode?"}

    Mode -->|"Local (default)"| AutoBase["b3 guard diff-scope (auto base: dirty WT -> HEAD; clean branch -> merge-base)"]
    AutoBase --> LocalMech["b3 guard mechanical-check (+ symbol-check on refactors) + verify-check on receipts"]
    LocalMech --> LocalNoise{"size_class == NOISE_ONLY?"}
    LocalNoise -->|"Yes + green checks"| LocalPass["PASS (skip LLM review)"]
    LocalNoise -->|"No"| ReviewPass["1 Delta-First Review Pass (contracts, ACs, correctness, security, perf, residue, tests)"]

    Mode -->|"GitHub PR (#id / URL)"| LoadRef["Open references/github-pr-review.md"]
    LoadRef --> PrMeta["gh pr view --json ... --jq ... (filtered context + ticket ACs + failed checks)"]
    PrMeta --> FilterNoise["Filter out lockfiles / minified / snapshots / generated"]
    FilterNoise --> FetchDiff["Local clone: 2-step fetch base + PR head + b3 guard --target-ref FETCH_HEAD (+ symbol-check); Remote: gh api"]
    FetchDiff --> ReviewPass

    ReviewPass --> ChatReport["Compact findings report in chat (CONFIRMED vs SPECULATIVE + checked/skipped dimensions)"]
    ChatReport --> PostGate{"User requested or authorized --post to GitHub PR?"}
    PostGate -->|"No"| Done["Done (read-only review)"]
    PostGate -->|"Yes"| SignalGate["Delegate to pr-feedback + b3 pr comment (CONFIRMED findings only; COMMENT default)"]
    SignalGate --> PostType{"Publication mode?"}
    PostType -->|"summary / both / --draft"| SummaryCmd["b3 pr comment (SHA-fresh review body via stdin JSON + remote object verification)"]
    PostType -->|"inline"| InlineCmd["b3 pr comment (diff-hunk validated inline threads on head_sha)"]
```

---

## 5. Run-Scoped Checkpoints & Context Budget Architecture

Checkpoints, immutable dispatch records (`dispatches/*.dispatch` via `run-dispatch`), and proof artifacts are isolated per run under `~/.b3/state/<repo-key>/ship/runs/<run_id>/` (and `research-ship/runs/<run_id>/`; `B3_STATE_DIR` env override supported for tests/CI) and addressed via per-worktree `current/<wt-key>` pointers, so normal runs never scan sibling history or dirty product working trees. `b3 guard run-check` inspects checkpoints, evidence, contracts, active reservations, adaptive `--packet` handoffs (governed by `[context]` `mode = "adaptive" | "native"`, `packet_max_bytes` `1024..=32768`, default `4096`, and `B3_CONTEXT_MODE`), minimal validated `--resume-packet` projections (`compact` / `json`, without re-reading stale history), `--accept-result`, and `check-worktree --health` in one read-only snapshot. `verify-run` bounds non-PASS console excerpts to `512 B`/line and `8192 B` total while persisting lossless raw `.verify.log` files on disk, and cross-run reuse validates candidates read-only via `verify-run --reuse-from <csv>` and `context-cache --action check --reuse-from <csv>` (`CONTEXT_REUSE_HIT` / `CONTEXT_REUSE_MISS`). Standalone `/b3-verify` receipts (`{RUN_DIR}/evidence/*.verify`) and standalone `/b3-review-loop` state (`{RUN_DIR}/review-loop/<slug>/`) resolve via `b3 guard new-run` / `resolve-run` under `<state_root>/<namespace>/runs/<run_id>/`. Canonical PR feedback state and PID locks live under `<git-common-dir>/b3/pr-feedback/` (shared across linked worktrees), while `.b3/pr-feedback/` is gitignored local scratch only.

```mermaid
flowchart LR
    Cur["~/.b3/state/<repo-key>/ship/current/<wt-key>"] --> RunDir["~/.b3/state/<repo-key>/ship/runs/run_id/ ({RUN_DIR})"]
    RunDir --> MP["master-plan.md (Invariants, Shared contracts, Tasks)"]
    RunDir --> PR["progress.md (run_status, SHAs, impl_agent, collapsed approaches)"]
    RunDir --> DI["dispatches/*.dispatch (b3-dispatch-v1 via run-dispatch)"]
    RunDir --> FN["findings.md (Sole monotonic R001.. log)"]
    RunDir --> AP["approach/T00N.md (optional: notes / detailed)"]
    RunDir --> EV["evidence/*.verify (b3-verify-v1 receipt + optional .log)"]
    RunDir --> LG["logs/ (optional: long failing test logs)"]

    StandaloneVer["{RUN_DIR}/evidence/*.verify (standalone /b3-verify receipts)"] -.->|"Resolved inside {RUN_DIR} via new-run / resolve-run"| Cur
    StandaloneRL["{RUN_DIR}/review-loop/slug/state.md (standalone loop state)"] -.->|"Resolved inside {RUN_DIR} via new-run / resolve-run"| Cur
    PrFb["git-common-dir/b3/pr-feedback/ (canonical PR state & PID locks)"] -.->|"Shared across linked worktrees (.b3/pr-feedback/ is gitignored scratch only)"| Cur
    Prune["b3 guard prune"] -.->|"Keeps newest 10 PASS; never deletes current/* or non-PASS"| RunDir
```

### Static Context Budgets (`b3 context measure --strict`)

All byte caps and `(bytes + 2) / 4` token estimates are measured in **canonical LF UTF-8 bytes** (identical across Windows PowerShell, Git Bash, macOS, and Linux) and enforced by `b3 context measure --strict` (`telemetry_scope: static_file_bytes_only (runtime_tokens=UNKNOWN)`; canonical thresholds live in [`../src/context.rs`](../src/context.rs)). See [`context-routing.md`](context-routing.md) for MCP-aware routing and cross-run `context-cache` reuse.

---

## 6. Adaptive Model Tiering & Bounded Escalation (3 LLM Tiers)

`b3 config get --route` resolves `[models]` in `config.toml` across **3 LLM tiers** (`economy`, `balanced`, `advanced`) with a `risk >= HIGH` floor and bounded reasoning-only escalation (`models.max_escalations`; non-reasoning failures such as `ordinary_test_failure` never escalate), alongside deterministic `0`-token `b3 guard` checks — see [`configuration.md`](configuration.md) and [`../review-loop/models.md`](../review-loop/models.md).

---

## 7. Opt-In Event Hooks Alongside Workflows (`b3 hook`)

When opted in via `b3 hook install` and `[hooks]` in `~/.b3/config.toml` (or `B3_HOOK_MODE` / `--mode`; project `.b3/config.toml` `[hooks]` is ignored), `b3 hook` adds `0`-token Tier 0 (`<10 ms`, `0` Git calls: secret paths, stray `.b3/` edits, high-risk commands) and Tier 1 (`BeforeCommit` → `guard::precommit` with `B3_VERIFY_RECEIPT` reuse, `BeforePush`/`BeforeMerge` → `guard::merge_policy`, `AfterFileWrite` staleness notices) protection around ad-hoc tool calls and Git operations. Heavy Tier 2 checks (`verify-run`, `review-inventory`, `review-ledger`, `symbol-check`, `check-wave`, `check-worktree`, `snapshot`) remain strictly inside `/b3-ship`, `/b3-research-ship`, and `/b3-review-loop`, and disabling event hooks (`hooks.mode = "off"`) never bypasses mandatory workflow `b3 guard` gates. Live IDE hook execution remains **`NOT_VERIFIED`**. Representative live IDE workflow validation is OPTIONAL from v2.9.7 under the [release validation policy](roadmap.md#release-validation-policy), not a waiver of mandatory native, platform or independent review gates; see [`hooks.md`](hooks.md) and [`../workflows/references/hook-integration.md`](../workflows/references/hook-integration.md).

---

## Related canonical documents

- Core `/b3-ship` & `/b3-research-ship` procedures & PR template: [`../workflows/ship.md`](../workflows/ship.md), [`../workflows/research-ship.md`](../workflows/research-ship.md), [`../workflows/references/clarification-gate.md`](../workflows/references/clarification-gate.md), [`../workflows/references/pr-template.md`](../workflows/references/pr-template.md)
- Core `/b3-review-loop` procedure: [`../review-loop/strategy.md`](../review-loop/strategy.md)
- Core `/b3-review` & PR feedback skills: [`../skills/engineering/code-review/SKILL.md`](../skills/engineering/code-review/SKILL.md), [`../skills/engineering/pr-feedback/SKILL.md`](../skills/engineering/pr-feedback/SKILL.md), [`../skills/engineering/code-review/references/review-quality.md`](../skills/engineering/code-review/references/review-quality.md), [`../skills/engineering/code-review/references/review-template.md`](../skills/engineering/code-review/references/review-template.md), [`../skills/engineering/code-review/references/github-pr-review.md`](../skills/engineering/code-review/references/github-pr-review.md)
- Configuration, Governance Policy & Event Hooks: [`configuration.md`](configuration.md), [`hooks.md`](hooks.md), [`../workflows/references/hook-integration.md`](../workflows/references/hook-integration.md)
- Deterministic CLI reference: [`../scripts/README.md`](../scripts/README.md)
- Architecture decisions: [`../research/decisions/decision-012-autodev-v2-hardening.md`](../research/decisions/decision-012-autodev-v2-hardening.md), [`../research/decisions/decision-013-host-neutral-multi-host-layout.md`](../research/decisions/decision-013-host-neutral-multi-host-layout.md), [`../research/decisions/decision-014-autodev-parallel-waves-and-mechanical-pass.md`](../research/decisions/decision-014-autodev-parallel-waves-and-mechanical-pass.md), [`../research/decisions/decision-015-evidence-gates-tripwires-and-context-budgets.md`](../research/decisions/decision-015-evidence-gates-tripwires-and-context-budgets.md), [`../research/decisions/decision-015-native-guard-event-hooks.md`](../research/decisions/decision-015-native-guard-event-hooks.md), [`../research/decisions/decision-016-standalone-commands-quality-and-context.md`](../research/decisions/decision-016-standalone-commands-quality-and-context.md), [`../research/decisions/decision-017-global-cursor-integration.md`](../research/decisions/decision-017-global-cursor-integration.md), [`../research/decisions/decision-018-research-ship-workflow.md`](../research/decisions/decision-018-research-ship-workflow.md)
