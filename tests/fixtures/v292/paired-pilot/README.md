# B3 Harness v2.9.2+ — Reproducible 14-Task Paired Pilot (`A / B / C`)

Isolated pilot specification and out-of-worker grader for comparing implementation quality before independent review.

## Arms

- **Arm A (Frozen Baseline):** `origin/main` (`3c36f070b99a40270926f0acfdb91da3c7cc4d8d`) without v2.9.2 shared Build method or required-case proof.
- **Arm B (Candidate Default):** v2.9.2 shared Build method (`skills/engineering/problem-solving/references/build-method.md`) + discriminating test controls + structured required-case proof (`b3 guard verify-run --required-case ...`).
- **Arm C (Optional Role — Not Added by Default):** Arm B + thin `b3-implementer` role **only** for workers already delegated (dispatch count unchanged). Retained only with measured live incremental benefit over B in correctness, ownership, or total cost.

## Task Corpus (`14` Tasks, Alternating `A / B / C` Order)

- `P01..P02`: 2 small edits (`XS`/`S` `LOW` fast path; provisional overhead target `<= 5%` after repeated trials, `0` added always-on context and `0` added dispatches)
- `P03..P04`: 2 business rules (zero vs absent; threshold equality and precedence)
- `P05..P06`: 2 async UI (`A -> B -> A` late error + stale response; request cancellation)
- `P07..P08`: 2 API/DB (serialized API contract; SQLite rollback + retry at zero stock)
- `P09..P10`: 2 CLI/state (same task ID across runs; required-case proof & freshness)
- `P11`: 1 refactor (behavior-preserving extraction with unchanged consumers)
- `P12`: 1 integration (producer/consumer wiring + `pending_shared_checks` handoff)
- `P13`: 1 dynamic route (Next.js `[id]`/`[...slug]`/`[[...slug]]` bracket preservation across wave, protected paths, and receipt round-trips; manifest spec for live trials, with native Rust coverage in `guard_security_and_behavior` / `src/fs.rs` rather than a JS replay fixture)
- `P14`: 1 retry/recovery (monotonic attempt identity, wrong-attempt rejection, and reused-read dependency freshness across consumers; manifest spec for live trials, with native Rust coverage in `run_intelligence` / `src/guard/verify.rs` rather than a JS replay fixture)

**Offline Replay vs Manifest-Only Scope:** `grader/grade.mjs` executes offline 3-stage JS replay fixtures for `2/14` tasks (`P05`, `P08`, reported in `replay_fixture_tasks`). The remaining `12/14` tasks (`P01..P04`, `P06..P07`, `P09..P14`, reported in `manifest_spec_only_tasks`) are manifest specifications and hidden grading criteria for live paired trials; `manifest_valid: true` validates the v1 specification (including arm identities, each arm appearing in every order position, and unique canonical required-case declarations), not actual execution of the arms or all 14 tasks. Each deterministic replay has separate `execution_observed` and `valid` results: a clean grade permits only the intended failing leaf and its suite aggregation in a RED invocation. Additional failures, cancellations, or inconsistent streams invalidate the grade; independent reason observations require their own consistent streams. An environment gap has `valid: null`, not a passing grade.

## Reproducible Commands

```bash
# 1. Run deterministic paired pilot validation and out-of-worker structured replay grader
node tests/fixtures/v292/paired-pilot/grader/grade.mjs

# 2. Run grader positive/negative mutation and local 3-snapshot summary controls
node --test tests/fixtures/v292/paired-pilot/grader/review.test.mjs

# 3. Opt-in local 3-snapshot summary from an existing B3 run directory (docs/roadmap.md §v2.9.2)
#    Reads metadata only (progress.md, evidence/*.verify, review-loop/*/ledger.md, dispatches/*.dispatch).
#    Excludes source code, prompts, credentials, and raw logs; emits UNKNOWN for unobserved telemetry.
node tests/fixtures/v292/paired-pilot/grader/grade.mjs --run-dir <RUN_DIR>

# 4. Run Rust required-case proof, 3-stage UI/SQLite replays, and cross-run ownership suites
cargo test --test guard_security_and_behavior v292_
cargo test --test plan_intelligence v292_

# 5. Verify zero always-on context growth and strict budgets
b3 context measure --strict
```

## Arms vs Roadmap Lifecycle Snapshots

- **Experiment Arms (`Arm A / Arm B / Arm C`):** Compare implementation configurations (`A` = frozen baseline, `B` = v2.9.2 Build + proof, `C` = optional `b3-implementer` deferred by default).
- **Lifecycle Snapshots (`Snapshot A / Snapshot B / Snapshot C`, per `docs/roadmap.md`):** Measure three moments of the **same** task run (`A` = after build/verification before review, `B` = after review and fixes, `C` = final independent grading) via `grade.mjs --run-dir <RUN_DIR>`.

## Live Multi-Host Protocol (`NOT_VERIFIED` / `UNKNOWN` Offline)

1. Check out frozen `base_sha` (`3c36f070b99a40270926f0acfdb91da3c7cc4d8d`) in isolated worktrees per arm (`A`, `B`, optional `C`) with identical model/effort routing, budgets, and review policy.
2. Keep `grader/` strictly outside worker worktrees and context.
3. Capture the **first candidate** after Build + verification + self-check (including uncommitted changes) *before* reviewer feedback; score **integrated candidates** separately.
4. Record every metric in `manifest.json::required_metrics`, break out small tasks (`P01..P02`), repeat discordant pairs where feasible, and emit `UNKNOWN` for any unavailable host telemetry (never infer tokens from file bytes or test counts).
