# B3 Harness v2.9.2 — Reproducible 12-Task Paired Pilot (`A / B / C`)

Isolated pilot specification and out-of-worker grader for comparing implementation quality before independent review.

## Arms

- **Arm A (Frozen Baseline):** `origin/main` (`3c36f070b99a40270926f0acfdb91da3c7cc4d8d`) without v2.9.2 shared Build method or required-case proof.
- **Arm B (Candidate Default):** v2.9.2 shared Build method (`skills/engineering/problem-solving/references/build-method.md`) + discriminating test controls + structured required-case proof (`b3 guard verify-run --required-case ...`).
- **Arm C (Optional Role — Not Added by Default):** Arm B + thin `b3-implementer` role **only** for workers already delegated (dispatch count unchanged). Retained only with measured live incremental benefit over B in correctness, ownership, or total cost.

## Task Corpus (`12` Tasks, Alternating `A / B / C` Order)

- `P01..P02`: 2 small edits (`XS`/`S` `LOW` fast path; provisional overhead target `<= 5%` after repeated trials, `0` added always-on context and `0` added dispatches)
- `P03..P04`: 2 business rules (zero vs absent; threshold equality and precedence)
- `P05..P06`: 2 async UI (`A -> B -> A` late error + stale response; request cancellation)
- `P07..P08`: 2 API/DB (serialized API contract; SQLite rollback + retry at zero stock)
- `P09..P10`: 2 CLI/state (same task ID across runs; required-case proof & freshness)
- `P11`: 1 refactor (behavior-preserving extraction with unchanged consumers)
- `P12`: 1 integration (producer/consumer wiring + `pending_shared_checks` handoff)

## Reproducible Commands

```bash
# 1. Run deterministic paired pilot validation and out-of-worker replay grader
node tests/fixtures/v292/paired-pilot/grader/grade.mjs

# 2. Run Rust required-case proof, 3-stage UI/SQLite replays, and cross-run ownership suites
cargo test --test guard_security_and_behavior v292_
cargo test --test plan_intelligence v292_

# 3. Verify zero always-on context growth and strict budgets
b3 context measure --strict
```

## Live Multi-Host Protocol (`NOT_VERIFIED` / `UNKNOWN` Offline)

1. Check out frozen `base_sha` (`3c36f070b99a40270926f0acfdb91da3c7cc4d8d`) in isolated worktrees per arm (`A`, `B`, optional `C`) with identical model/effort routing, budgets, and review policy.
2. Keep `grader/` strictly outside worker worktrees and context.
3. Capture the **first candidate** after Build + verification + self-check (including uncommitted changes) *before* reviewer feedback; score **integrated candidates** separately.
4. Record every metric in `manifest.json::required_metrics`, break out small tasks (`P01..P02`), repeat discordant pairs where feasible, and emit `UNKNOWN` for any unavailable host telemetry (never infer tokens from file bytes or test counts).
