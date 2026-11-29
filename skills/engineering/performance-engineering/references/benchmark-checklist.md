# Benchmark & regression checklist

Reference for [`../SKILL.md`](../SKILL.md). Load before asserting any speedup or validating a performance claim.

## 1. Pre-declare metric & noise floor

- Declare the target metric (`p50`/`p95`/`p99` latency, RPS, peak RSS, alloc bytes/op) and pass threshold **before** editing.
- Measure run-to-run variance on an unchanged baseline to set the noise floor; deltas inside the noise floor are noise, not speedups.

## 2. Prod-tuned parity

- Match production build flags, realistic dataset size/skew, and production pooling/concurrency limits.
- Warm JIT, caches, and connection/worker pools before timed runs unless cold-start is the stated target; disable debug logs and trace profilers.

## 3. Amdahl ceiling check

- Measure the hot path's share `s` of total E2E cost first.
- Verify any claimed E2E speedup does not exceed `1 / (1 - s)` (e.g., cutting a 20% slice yields at most 25% E2E gain); higher claims signal confounded setup or altered semantics.

## 4. Correctness & work-actually-ran assertions

- Assert zero unexpected errors, dropped work, or relaxed timeouts across every run.
- Assert output equivalence and that intended work actually ran (guard against dead-code elimination, constant folding, empty-result short-circuits, or stale cache hits).

## 5. Interleaved A/B protocol (`>= 5` runs)

- Execute **at least 5 interleaved A/B pairs** (`A, B, A, B, ...` or randomized pair order) on identical hardware and load to cancel thermal, GC, and drift noise.
- Report **median and full range (`min..max`)** for A and B — never cherry-pick best-of-N or omit variance.

## 6. Explicit `INCONCLUSIVE` gate

Mark **`INCONCLUSIVE`** (never `PASS`) when no unchanged baseline exists, changes/environments are confounded, A/B ranges overlap inside the noise floor, or unexplained bimodal spikes appear.
