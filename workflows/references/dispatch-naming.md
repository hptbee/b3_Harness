# Subagent dispatch, adaptive scheduling & orchestration (on-demand)

Canonical orchestration, [clarification](clarification-gate.md), and [hook](hook-integration.md) contract across 14 B3 commands (`/b3-plan`, `/b3-implement`, `/b3-debug`, `/b3-research`, `/b3-audit`, `/b3-review`, `/b3-refactor`, `/b3-verify`, `/b3-review-loop`, `/b3-ship`, `/b3-research-ship`, `/b3-pr-{resolve,reply,comment}`); load [static-analysis](static-analysis.md) **only when** code analysis/verify/review applies. Load once; never copy into briefs.

- **Canonical roles & aliases:** Keep `agents/b3-*.md` stems/`name:` stable (`b3-reviewer`, `b3-fixer`, `b3-{security,architecture,performance}-reviewer`). Prefer lowercase kebab-case aliases when supported: `b3-impl-<task-id-lower>`, `b3-review-u<NN>-p<K>`, `b3-fix-p<K>`, `b3-research-<slug>`, `b3-verify-<slug>`; never block on naming.
- **Session IDs & no nesting:** Store host IDs separately; workers run direct (0 nesting). Optional native Bugbot (`review.bugbot != off`) runs parent-owned alongside `b3-reviewer` (`convergence.md` §5).

## Model routing & preferences

- Read once/dispatch via `b3 config` (`config.toml` > defaults); route subagents, tiers, fallback, and escalation (`--escalations <n> --trigger <t> --available-models <csv>`) via `b3 config get --route <role> --complexity <low|medium|high> --risk <LOW|MEDIUM|HIGH|CRITICAL> --host <host> [--inherit] --json`.
- **Fast-path:** 1-unit `XS` + `inline` runs inline on `main` when model is inherited or matches `main`, and `requested_reasoning_effort` is unset or confirmed active. Else dispatch `b3-impl-<task-id-lower>`.
- **Native dispatch:** Use `dispatch_overrides` only for exposed fields (Codex `model`/`reasoning_effort`, Claude `model`/`effort`). See [host mapping](../../adapters/README.md#native-model-and-reasoning-dispatch) for Cursor, Antigravity, & unexposed fields; keep settings, agents, & packets intact; record effective values from metadata.
- **`--inherit`:** Shared across commands; sets `requested_model: "inherit"`, bypasses TOML/escalation across phases, reviews, & exact `--run-id`/`--namespace` resume (`invocation_inherit: true` in `progress.md`), emits `dispatch_overrides: {}` (`codex`/`claude_code`); `{"model":"inherit"}` (`cursor`/`antigravity`), keeps config/agents intact; flags `UNKNOWN`/`INCOMPLETE` + `CAPABILITY_WARNING` on conflicts/unverified.
- **Capability gate:** Check `config_warnings` & `capability_warning`. For HIGH/CRITICAL resolve mandatory model/effort/review capability first, else `INCOMPLETE`.

## Continuous scheduling & safe integration contract

- **Incremental verified commits:** Split large work into logical, verifiable units and commit each verified, reviewed unit at the earliest safe point under single-writer ownership (never wait for unrelated tasks; batch verify safely without delaying commits; cumulative final review only for cross-cutting issues, never re-reviewing unchanged verified work; no arbitrary quotas, forced splits, or auto-push/merge).
- **Critical-path ordering:** Rank ready tasks by (1) critical-path impact, (2) downstream unlocks (`src/guard/plan.rs` ties by ID), and (3) grounded scope/effort & risk/isolation cost. Never stall ready independent work behind wave barriers.
- **Event-driven dispatch:** Waves are incremental dispatch batches, not completion barriers. On worker exit, validate, update state, recompute ready tasks, and evaluate `Active Workers + Newly Ready Candidates`.
- **`TASK_VERIFIED != DEPENDENCY_OUTPUT_AVAILABLE`:** Dependent `B` (`depends_on: [A]`) is ready **only** when `A` is verified **and** output is available:
  - `SHARED_READ_ONLY`/research: artifact written, `evidence-check` ok, `output_ready`.
  - `SHARED_DISJOINT_WRITES`: `A` verified + stable (`output_ready`). **Never `git commit` in a shared WT while peer writers run**; pass `A`'s files via `--verified-dirty-paths` until quiescent.
  - `ISOLATED_WRITES`: integrate `A` (`integrated`) first; passing in `wt-a` alone is insufficient.
- **Adaptive concurrency & lean packets:** Scale by work, budgets, host limits, & cost (`check-wave --partition` reads `parallel.max_concurrency` — def `4..=16`, `1..64` — and `parallel.execution_mode`; honor `SEQUENTIAL`/`ISOLATED_WRITES`, `1` on `SINGLE_AGENT_LIMIT`). Pass `<=25L` packets (`approach`/targets minus `## Inspected`, `files`/`read_only_deps`, check/scope, 1L `context_hint:`, skill; no orchestrator docs); workers return receipts + `pending_shared_checks`. Reuse MCPs (`context-routing.md`) & subsystem workers (fresh reviews). Parent owns discovery (`static-analysis.md` when applicable), `BATCH`/`FULL` checks, clarification, state, integration, commits, & PRs.

## 4 adaptive isolation modes (least-expensive-safe)

1. `SHARED_READ_ONLY`: concurrent read-only work (`REUSE`/missing checks, review) via `check-wave --partition` (`TaskId=none`/`[]` + `--wave-reads`) in 1 WT (no temp files/WTs/commits); catches RW conflicts.
2. `SHARED_DISJOINT_WRITES`: concurrent shared-WT writers **only** when: (a) `check-wave --partition` clears non-`.` disjoint writes with 0 RW/dirty/protected conflicts; (b) `LOCAL` checks don't collide (else Parent `BATCH`); (c) workers do no Git mutations; (d) Parent runs pre-integration `mechanical-check` + post-integration `verify-run` (`--reuse-from`) + cross-unit review (`review-loop/strategy.md`). Escalate to `ISOLATED_WRITES`/`SEQUENTIAL` if OS isolation is needed.
3. `ISOLATED_WRITES`: `git worktree` per writer when independent incremental commits materially boost throughput, or for high risk, uncertain scope, colliding side effects, or strict attribution (no unneeded WTs). Verify via `b3 guard check-worktree --repo-root <wt> --require-isolated --expected-root <parent> --expected-base-sha <sha> --peer-roots <other_wts>` (`linked=true` `isolated=true`, non-nested; `worktree_identity_failed`→`SEQUENTIAL`).
4. `SEQUENTIAL`: fallback when parallel dispatch is unjustified/blocked (`single_ready_task`, `trivial_overhead`, `dependency_chain`, `shared_write_conflict`, `read_write_conflict`, `unsafe_shared_side_effects`, `dirty_scope_conflict`, `no_host_isolation`, `sequential_host_fallback`, `malformed_wave_output`, `worktree_identity_failed`, `bounded_concurrency`). Disclose reason code when independent work exists. Disjoint source files do **not** imply runtime independence — colliding ports, DBs, build/temp dirs, or mutable fixtures trigger `unsafe_shared_side_effects` (`SEQUENTIAL`/`BATCH`).

## Active-worker admission, ownership & incremental integration

- **Admission (`b3 guard check-wave`):** `check-wave --partition --max-concurrency <N> --wave-specs <ready> [--wave-reads <csv>] [--active-specs <csv>] [--active-reads <csv>] [--verified-dirty-paths <csv>] [--protected-paths <csv>] [--ignore-dirty-paths <csv>] [--check-dirty-scope] [--expected-base-sha <sha>]`:
  - Reject `.` writer ownership; `--protected-paths` guards `.git/`, `.b3/`, ledgers/manifests, `evidence-index.md`, authority records, `single_writer_paths` (no symlinks/junctions).
  - Run `admitted_tasks` (`<= available_slots`), queue `deferred_tasks`, fail closed on duplicate TaskIds (`WAVE_FAIL`), `UNEXPECTED_DIRTY` (`WAVE_BASE_MISMATCH`), or malformed output (`SEQUENTIAL` `malformed_wave_output`/`BLOCKED`).
- **`mechanical-check` ownership:** Run `b3 guard mechanical-check --base-sha <sha> --allowed-paths <owned> [--wave-specs <T=owned;...>] [--worker-changes <T=chg;...> | --worker-roots <T=wt;...> [--worker-bases <T=sha;...>]] [--protected-paths <csv>] [--dirty-digests <csv>] [--ignore-dirty-paths <csv>] [--obsoletes <csv>]`:
  - `UNVERIFIED_COMBINED_ONLY` (`0`, shared disjoint), `CALLER_ATTRIBUTED` (`0`, `--worker-changes`), `VERIFIED_PER_WORKER` (`0`, `--worker-roots`), `PARTIAL_ATTRIBUTION` (`2`, `missing_worker`), `VIOLATION` (`2`, `stale_base_conflict`/cross-worker/protected/dirty tamper).
- **Safe integration, failure & resume (`Cursor`, `Claude Code`, `Codex`, `Antigravity`):**
  - When Parent integrates `A` (`sha_A`) while isolated `E` (`wt-e`) stays at `sha_0`, never silently rebase active `wt-e`; verify `E` via `mechanical-check --base-sha <sha_A> --worker-roots "E=<wt-e>" --worker-bases "E=<sha_0>"` (fails closed `stale_base_conflict` on overlap).
  - On partial failure (`C` fails, `D` passes, `E` runs), isolate `C`, keep `D`'s output and `E` running; never run destructive `git reset` across peers.
  - Reconcile `progress.md`; keep `(impl_agent, dispatch_plan_version, dispatch_fingerprint)` immutable until exit (≠ reconciled `plan_version`/approach); accept unaffected work across bumps. Reject stale results, revoke `readiness`/`integration`/stale evidence before downstream use (`history!=proof`), block redispatch while old workers write `files` (`--active-specs`), & re-run `check-freshness`/`verify-check`.
  - Degrade to `SEQUENTIAL` if isolation/subagents unavailable (`SINGLE_AGENT_LIMIT` blocks `PASS` on `HIGH`/`CRITICAL`; never claim `PARALLEL`). Keep `progress.md`, `findings.md`, ledgers/manifests, authority pins, PRs, & `precommit` single-writer.
- **Status (`last_wave:`):** `dispatch=PARALLEL agents=<N> isolation=<mode>` or `dispatch=SEQUENTIAL reason=<code>`.
