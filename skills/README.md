# Skills

Reusable methods. Standard: [`docs/skill-standard.md`](../docs/skill-standard.md).

## Engineering (foundation + synthesis)

| Skill | Problem |
| --- | --- |
| `engineering/research-engineering-patterns` | Adapt external patterns without copying them |
| `engineering/verification` | Evidence vs assertion |
| `engineering/problem-solving` | Understand → plan → implement → verify |
| `engineering/code-review` | One honest review pass on a defined change |
| `engineering/debugging` | Root cause before patching |
| `engineering/testing-strategy` | Honest tests for the risk (not TDD iron law) |
| `engineering/planning` | Executable multi-step plan, decomposition order & 3-way deps |
| `engineering/specification-engineering` | Behavioral ACs, `REQ/INV` traceability & spec-only verification |
| `engineering/refactoring` | Behavior-preserving structure change & dependency hygiene |
| `engineering/performance-engineering` | Profile-first performance optimization & A/B benchmarking outside React/Three.js |
| `engineering/observability-reliability` | Correlation, structured telemetry, outbound resilience, DLQ & outbox |
| `engineering/concurrency-safety` | Cross-stack race conditions, TOCTOU, atomic CAS & lock ordering |
| `engineering/context-engineering` | Cross-file navigation, impact tracing, validated context reuse & authorized run recovery |
| `engineering/pr-feedback` | PR feedback lifecycle: resolve threads, reply, publish verified reviews |

## Frontend

| Skill | Problem |
| --- | --- |
| `frontend/react-components` | Hierarchy, state ownership, composition |
| `frontend/react-hooks` | Effects, deps, derived state, async UI |
| `frontend/typescript-contracts` | Types and boundary validation (also used from Node APIs) |
| `frontend/react-performance` | Waterfalls, bundle, re-renders, lists (after measure) |
| `frontend/accessibility` | WCAG-backed UI a11y |

## Backend

| Skill | Problem |
| --- | --- |
| `backend/nodejs-runtime` | Event loop, shutdown, Node process safety |
| `backend/api-design` | Contracts, errors, pagination, compatibility |
| `backend/api-security` | OWASP API Top 10 + authn/z |
| `backend/database-engineering` | Engine-neutral SQL, ORM query shape/N+1/tracking, schema/indexes, zero-downtime DDL, pooling & PITR |
| `backend/csharp-async` | Task, cancellation, dispose, NRT |
| `backend/aspnet-core` | DI, middleware, hosting, ProblemDetails |

## Architecture / Three.js

| Skill | Problem |
| --- | --- |
| `architecture/simplest-correct` | Complexity needs a named requirement |
| `threejs/threejs-resources` | Dispose / GPU resource lifecycle |
| `threejs/threejs-performance` | Draw calls, loop allocations, GPU cost |
| `threejs/react-three-fiber` | R3F integration boundary |

Empty category directories are omitted. Do not add placeholder skills.

Provenance: `research/decisions/decision-008-skill-synthesis.md`, `research/decisions/decision-019-full-system-skill-synthesis.md`.
