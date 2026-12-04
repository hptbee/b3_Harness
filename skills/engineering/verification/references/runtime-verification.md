# Runtime Verification (On-Demand)

On-demand reference for [`../SKILL.md`](../SKILL.md) and [`../../testing-strategy/SKILL.md`](../../testing-strategy/SKILL.md) when proving live application behavior. Hard rules: [`../../../../rules/verification.md`](../../../../rules/verification.md).

> **Core distinction:** Build/compile success, static typechecks, file timestamps (`mtime`), and mocked unit tests **never** prove live runtime behavior. When a live runtime environment, server, database, or browser is unavailable, report **`UNKNOWN / INCOMPLETE`** with the exact blocker — never `PASS`.

## Minimal Env Discovery & Instance Binding

- Discover only the product's documented run/test profile, target URL/port, and DB/env requirements (`AGENTS.md`, README, package scripts) before probing.
- Bind every probe to the intended repo/worktree, `HEAD`/build artifact, and PID/port (an already-listening port from another worktree or stale daemon is **not** proof of the candidate).
- Clean up only task-owned processes/resources on bounded timeouts; never kill arbitrary processes by port or reset shared user DBs.

## Live Runtime Verification Checklist

Select only the probes matching the changed surface:

1. **App boot / startup probe:**
   - Start the real process/container with production-like config/env validation (avoid test-only bypass flags).
   - Verify port bind, health/readiness endpoints, startup migrations/bootstrap, and clean shutdown (no fatal logs or unhandled rejections).
2. **HTTP / API round-trip + negative & authz checks:**
   - Exercise real serialized HTTP/RPC requests against the running server (not handler-only mocks).
   - Verify success schema/status codes **and** negative boundaries: invalid payload (`400`/`422`), unauthenticated (`401`), unauthorized cross-tenant/role access (`403`), missing resource (`404`), and conflict/idempotency (`409`).
3. **UI / browser E2E + accessibility state flow:**
   - Drive real rendered UI in a headless/live browser: navigation, form submission, loading/empty/error states, and persistence across reload.
   - Check keyboard navigation, focus management, accessible names/roles, contrast, and zero uncaught console/page errors or failed network requests.
4. **DB migration / rollback round-trip:**
   - Run migrations against the real target DB engine (not an in-memory dialect stand-in): `up` -> verify schema/constraints/indexes with real queries -> `down`/rollback -> re-`up` idempotency.
   - Confirm non-destructive handling of existing rows and connection-pool/transaction behavior.
5. **Worker / queue execution:**
   - Enqueue a real job -> observe worker claim, processing, completion/ack, and persisted side effect.
   - Probe retry, backoff, dead-letter routing, timeout handling, and duplicate delivery idempotency.

## Outcome Rules

- Every claimed runtime behavior requires executed command output, HTTP/UI/DB/worker trace, and current-tree receipt (`b3 guard verify-run`).
- Partial coverage (e.g., happy path ran, authz or rollback unrun) → report verified scope explicitly and label unverified claims **`UNKNOWN / INCOMPLETE`**.
