---
name: performance-engineering
description: "Use for profiling, latency/throughput, CPU/memory/I-O/contention, caching, benchmarks outside React/Three.js. Not for blind micro-tuning without baseline."
---

# Performance engineering

Measure first, locate the limiting resource, apply the highest-leverage fix, then prove the delta under production-parity conditions.

## When to Use

- Latency (`p50`/`p95`/`p99`), throughput, memory/GC, disk/network I-O, or lock/queue contention bottlenecks outside stack-specific skills
- Caching, batching, pagination, or algorithmic complexity tuning
- Validating a claimed optimization with repeatable benchmarks
- **Not for:** blind micro-tuning without baseline data, pure structural refactoring (`refactoring`), or stack-specific bottlenecks covered directly by `react-performance`, `nodejs-runtime`, `csharp-async`, `database-engineering`, `api-design`, `threejs-performance`, `threejs-resources`, or `react-three-fiber` (route there first).

## Method

1. **Baseline profile and limiter.** Reuse recorded measurements and profiling when they identify the limiter and match the baseline revision and tree, build, environment, workload, and metric. Reproduce missing or stale evidence at realistic volumes and skew before editing. Distinguish tail latency (`p95`/`p99`) from mean throughput (`p50`/RPS).
2. **Apply the 6-lever hierarchy in order** (stop at the first lever that satisfies the target):
   1. **Eliminate unused work:** remove redundant calls, dead serialization, extra copies, or speculative fetches.
   2. **Cache / dedupe:** cache or coalesce stable reads with explicit invalidation, TTL, bounded capacity, and key/tenant isolation.
   3. **Bound / paginate / lower complexity:** add pagination, streaming, indexes, or better asymptotic bounds (`O(n^2)` to `O(n log n)`/`O(n)`).
   4. **Defer off-critical-path:** move non-blocking work to async queues or background jobs while preserving durability and backpressure.
   5. **Batch / async / concurrency:** coalesce round-trips, pool connections/workers, and narrow lock scope or shard contention.
   6. **Hot-path micro-tune:** reuse buffers, reduce allocations, or tune inner loops **only** after levers 1-5 and profiler proof on that hot path.
3. **Benchmark gating:** preserve error handling, security boundaries, and output equivalence before timing; never ship unmeasured hot-path rewrites as proven wins.

## Benchmark & Regression Discipline

Before asserting any speedup or regression fix, load [`benchmark-checklist.md`](references/benchmark-checklist.md): pre-declare target metric and noise floor, verify prod-tuned parity and Amdahl ceiling, assert correctness and that work actually ran, and use `>= 5` interleaved A/B pairs reporting median + range. Reuse complete recorded pairs only when both source trees, the workload, and the execution conditions match the claim. A reusable baseline profile can guide the edit while a changed treatment still requires its own comparison.

## Failure Handling

- Missing baseline, unisolated changes, or unexplained noise / overlapping A/B ranges → mark **`INCONCLUSIVE`**; do not claim speedup.
- Claimed gain violates correctness, drops errors, or exceeds the Amdahl ceiling for the measured hot path → reject and re-profile.
- Only cold paths remain → stop; do not trade maintainability for unmeasured micro-tuning.
