# Subagent dispatch, adaptive scheduling & orchestration (on-demand)

All 14 B3 commands: load once, link from briefs. Use [clarification](clarification-gate.md), [hooks](hook-integration.md) and [static analysis](static-analysis.md) as applicable.

- **Roles & aliases:** Keep `agents/b3-*.md` stable (`b3-{planner,reviewer,fixer}`, `b3-{security,architecture,performance}-reviewer`). Aliases: `b3-plan-<slug>`, `b3-impl-<task-id-lower>`, `b3-review-u<NN>-p<K>`, `b3-fix-p<K>`, `b3-research-<slug>`, `b3-verify-<slug>`.
- **Session IDs & no nesting:** Separate host IDs; workers run direct (0 nesting). Optional Bugbot (`review.bugbot != off`) runs parent-owned alongside `b3-reviewer` (`convergence.md` §5).

## Model routing & preferences

- **Route owner:** Standalone resolves once; Parent resolves per dispatch, including inline. Use `b3 config get --route <role> --complexity <low|medium|high> --risk <LOW|MEDIUM|HIGH|CRITICAL> --host <host> [--inherit] --json` (config.toml > defaults; tiers/fallback/escalation: `--escalations <n> --trigger <t> --available-models <csv>`).
- **Route freshness:** Reuse current authorized brief on identical role/complexity/risk/host/preferences/authorization/requested model-effort/capability/trigger/escalation/inheritance inputs, incl. resume. Dispatched worker consumes assigned route; report drift/missing/ambiguous route to Parent for reevaluation; no silent reroute or assumed inheritance.
- **Fast-path:** Eligible inline work runs on `main` only when model is inherited or matches `main`, and `requested_reasoning_effort` is unset or confirmed active. Else dispatch `b3-impl-<task-id-lower>`.
- **Native dispatch:** Apply exposed `dispatch_overrides` only (Codex `model`/`reasoning_effort`, Claude `model`/`effort`); see [host mapping](../../adapters/README.md#native-model-and-reasoning-dispatch). Keep settings/agents/packets intact. Requested/inherited != actual confirmed by host metadata; unconfirmed actual UNKNOWN.
- **`--inherit`:** All commands; `requested_model: "inherit"`; bypass TOML/escalation across phases/reviews/exact `--run-id`/`--namespace` resume (`invocation_inherit: true` in `progress.md`); `dispatch_overrides: {}` (Codex/Claude), `{"model":"inherit"}` (Cursor/Antigravity). No bypass of authorization, risk, actual capability, independent review or verification.
- **Capability gate:** Check `config_warnings` & `capability_warning`; report `CAPABILITY_WARNING` on conflicts/unverified. Unresolved mandatory HIGH/CRITICAL model/effort/review capability is `INCOMPLETE`.

## Continuous scheduling & safe integration contract

- **Incremental verified commits:** Commit logical verified, reviewed units at earliest safe point under single-writer ownership (never wait for unrelated tasks; batch without delaying commits; cumulative review only cross-cutting; never re-review unchanged verified work; no quotas, forced splits, or auto-push/merge).
- **Critical-path ordering:** Native eligible order: critical path, downstream unlocks, task ID. Choose inline/sequential/parallel by risk, isolation, handoff, verify/integration cost.
- **Event-driven dispatch:** Recompute eligibility/slots on worker/verify/integration/dependency changes. Admit current batch only; keep unrelated work moving.
- **`TASK_VERIFIED != DEPENDENCY_OUTPUT_AVAILABLE`:** Dependent `B` (`depends_on: [A]`) is ready **only** when `A` is verified **and** output is available:
  - `SHARED_READ_ONLY`/research: artifact written, `evidence-check` ok, `output_ready`.
  - `SHARED_DISJOINT_WRITES`: `A` verified + stable (`output_ready`). **Never `git commit` in a shared WT while peer writers run**; pass `A`'s files via `--verified-dirty-paths` until quiescent.
  - `ISOLATED_WRITES`: integrate `A` (`integrated`) first; passing in `wt-a` alone is insufficient.
- **Adaptive concurrency & lean packets:** Cap by safe host capacity and handoff cost. `check-wave --partition` uses `parallel.max_concurrency` (default `4..=16`, range `1..64`). Numeric flag only lowers run ceiling; sequential remains serial. Use `1` on `SINGLE_AGENT_LIMIT`. Pass or reuse matching `<=25L` packets (targets, `files`/`read_only_deps`, check/scope, 1L `context_hint:`, skill). Workers return receipts + `pending_shared_checks`. Parent owns shared discovery, `BATCH`/`FULL` checks, clarification, state, integration, commits and PRs.

## 4 adaptive isolation modes (least-expensive-safe)

1. `SHARED_READ_ONLY`: read-only work (no writes/temp files/WTs/commits). Lifecycle/concurrent writers use `check-wave --partition` (`TaskId=none`/`[]` + `--wave-reads`) to catch RW conflicts; standalone `/b3-audit`, `/b3-review`, `/b3-research` skip state/guards.
2. `SHARED_DISJOINT_WRITES`: concurrent shared-WT writers **only** when: (a) `check-wave --partition` clears non-`.` disjoint writes with 0 RW/dirty/protected conflicts; (b) `LOCAL` checks don't collide (else Parent `BATCH`); (c) workers do no Git mutations; (d) Parent runs pre-integration `mechanical-check` + post-integration `verify-run` (`--reuse-from`) + cross-unit review (`review-loop/strategy.md`). Escalate to `ISOLATED_WRITES`/`SEQUENTIAL` if OS isolation is needed.
3. `ISOLATED_WRITES`: `git worktree` per writer when independent incremental commits materially boost throughput, or high risk, uncertain scope, colliding side effects, strict attribution (no unneeded WTs). Verify via `b3 guard check-worktree --repo-root <wt> --require-isolated --expected-root <parent> --expected-base-sha <sha> --peer-roots <other_wts>` (`linked=true` `isolated=true`, non-nested; `worktree_identity_failed`→`SEQUENTIAL`).
4. `SEQUENTIAL`: fallback when parallel dispatch is unjustified/blocked (`single_ready_task`, `trivial_overhead`, `dependency_chain`, `shared_write_conflict`, `read_write_conflict`, `unsafe_shared_side_effects`, `dirty_scope_conflict`, `no_host_isolation`, `sequential_host_fallback`, `malformed_wave_output`, `worktree_identity_failed`, `bounded_concurrency`). Disclose reason code when independent work exists. Declare mutable fixture paths in ownership. Worktrees can still share ports, DBs or external resources. Defer collisions (`unsafe_shared_side_effects`) or Parent `BATCH`; keep safe peers running.

## Active-worker admission, ownership & incremental integration

- **Admission (`b3 guard check-wave`):** `check-wave --partition --max-concurrency <N> --wave-specs <ready> [--wave-reads <csv>] [--active-specs <csv>] [--active-reads <csv>] [--verified-dirty-paths <csv>] [--protected-paths <csv>] [--ignore-dirty-paths <csv>] [--check-dirty-scope] [--expected-base-sha <sha>]`:
  - Reject `.` writer ownership; `--protected-paths` guards `.git/`, `.b3/`, ledgers/manifests, `evidence-index.md`, authority records, `single_writer_paths` (no symlinks/junctions).
  - Lifecycle/writer runs: start `admitted_tasks`, queue `deferred_tasks` (counts separate empty vs ID `none`). On conflict-only exit 2, recheck `sequential_fallback_task` alone with fresh state, same base/protections, and task reads. Record before active/writes; wait on `DISPATCH_CAPACITY_EXHAUSTED`, reconcile on `DISPATCH_RECOVERY_REQUIRED`; other errors block. Standalone read-only `/b3-audit`, `/b3-review`, `/b3-research` require no reservation or state.
- **`mechanical-check` ownership:** Run `b3 guard mechanical-check --base-sha <sha> --allowed-paths <owned> [--wave-specs <T=owned;...>] [--worker-changes <T=chg;...> | --worker-roots <T=wt;...> [--worker-bases <T=sha;...>]] [--protected-paths <csv>] [--dirty-digests <csv>] [--ignore-dirty-paths <csv>] [--obsoletes <csv>]`:
  - `UNVERIFIED_COMBINED_ONLY` (`0`, shared disjoint), `CALLER_ATTRIBUTED` (`0`, `--worker-changes`), `VERIFIED_PER_WORKER` (`0`, `--worker-roots`), `PARTIAL_ATTRIBUTION` (`2`, `missing_worker`), `VIOLATION` (`2`, `stale_base_conflict`/cross-worker/protected/dirty tamper).
- **Safe integration, failure & resume (`Cursor`, `Claude Code`, `Codex`, `Antigravity`):**
  - Parent integrates `A` (`sha_A`) while `E` (`wt-e`) stays at `sha_0`: never silently rebase active `wt-e`; verify `E` via `mechanical-check --base-sha <sha_A> --worker-roots "E=<wt-e>" --worker-bases "E=<sha_0>"` (fails closed `stale_base_conflict` on overlap).
  - Keep reads through exit in checkpoint or via exit `--read-paths`.
  - On partial failure (`C` fails, `D` passes, `E` runs), isolate `C`, keep `D`'s output and `E` running; never run destructive `git reset` across peers.
  - Reconcile `progress.md`; keep `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` immutable until exit (≠ reconciled `plan_version`/approach); accept unaffected work across bumps. Reject stale results, revoke `readiness`/`integration`/stale evidence before downstream use (`history!=proof`), block redispatch while old workers write `files` (`--active-specs`), & re-run `check-freshness`/`verify-check`.
  - Degrade to `SEQUENTIAL` if isolation/subagents unavailable (`SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL`; never claim `PARALLEL`). Keep `progress.md`, `findings.md`, ledgers/manifests, authority pins, PRs, & `precommit` single-writer.
- **Status (`last_wave:`):** `dispatch=PARALLEL agents=<N> isolation=<mode>` or `dispatch=SEQUENTIAL reason=<code>`.
