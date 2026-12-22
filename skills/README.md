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
| `frontend/react-components` | Hierarchy, state/key identity, composition, forms, hooks, effects & async UI cleanup |
| `frontend/typescript-contracts` | TS/JS boundary validation, unions, narrowing, falsy/JSON drift & module boundaries |
| `frontend/react-performance` | Framework-neutral React waterfalls, bundle, re-renders, lists & optional RSC (after measure) |
| `frontend/accessibility` | Semantic HTML, keyboard/focus/dialog/form authoring & WCAG 2.2 AA |

## Backend

| Skill | Problem |
| --- | --- |
| `backend/nodejs-runtime` | Node LTS event loop, promises/AbortSignal, stream `pipeline`, HTTP timeouts, `SIGTERM` drain & ESM/CJS |
| `backend/api-design` | Contracts, errors, pagination, wire precision, compatibility & idempotency |
| `backend/api-security` | OWASP API Top 10 + authn/z |
| `backend/database-engineering` | Engine-neutral SQL, ORM query shape/N+1/tracking, schema/indexes, zero-downtime DDL, pooling & PITR |
| `backend/dotnet-backend` | .NET/C# async, CancellationToken, IDisposable, NRT, ASP.NET Core DI lifetimes, middleware order & hosted services |

## Architecture / Three.js

| Skill | Problem |
| --- | --- |
| `architecture/simplest-correct` | Complexity needs a named requirement |
| `threejs/threejs` | GPU resource ownership/disposal, measured draw-call/frame-loop performance & React Three Fiber integration |

Empty category directories are omitted. Do not add placeholder skills.

Provenance: `research/decisions/decision-008-skill-synthesis.md`, `research/decisions/decision-019-full-system-skill-synthesis.md`, `research/decisions/decision-020-v2-1-intelligent-minimalism.md`, `research/decisions/decision-024-v2-9-2-domain-skill-effectiveness.md`.
