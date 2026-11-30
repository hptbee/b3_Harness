---
name: react-performance
description: "Use for slow React/Next UI: waterfalls, bundle size, re-renders, large lists, client/server fetch. Not for component hierarchy, Three.js, a11y, or unmeasured memo."
---

# React performance

Fix real cost. Measure before memo. Do not sprinkle memo by default.

## When to use

- Slow page load, serial awaits, oversized JS bundles or RSC payloads
- Re-render storms, janking large lists, expensive work in render

## When not to use

- Structure/state ownership → `react-components`
- Hook identity ("should I useCallback?") with no measured issue → `react-hooks`
- GPU/draw calls → `threejs-performance`; R3F `useFrame` → `react-three-fiber`
- Copy/label PRs or "make it faster" with no symptom/profile → do not optimize

## Procedure

Follow `../../engineering/performance-engineering/SKILL.md` for baseline/after measurement discipline, then address React/Next hotspots in impact order:

1. **Waterfalls:** run independent async work in `Promise.all`; don't await unused branches; start fetches early.
2. **Bundle:** avoid barrel imports of huge packages; dynamic-import heavy client UI.
3. **Server:** don't serialize fat DB rows to client components; no request-scoped mutable module state; use framework per-request dedupe (`cache()`).
4. **Client fetch:** dedupe and abort stale requests; avoid request stampedes.
5. **Re-renders:** subscribe to narrow state slices; derive booleans; never declare components inside render.
6. **Lists:** virtualize/window only **measured** large lists that jank — not ten rows.
7. **Expensive compute & memo:** move heavy work out of render or memo **only after** React Profiler shows commit cost; memoize last around proven expensive subtrees.

Open `references/checklist.md` for profiler smells.

## Verification

Before/after evidence from React Profiler, bundle analyzer, or Network waterfall. Without measurement → INCOMPLETE, not "optimized".

## Failure handling

- Next.js-only APIs (`after()`, `cache()`) — **version-sensitive**; skip if not Next
- No profiler available → qualitative notes only, labeled INCOMPLETE

## Provenance

ADAPT `vercel-labs/agent-skills` `react-best-practices` impact ranking (MIT; rewritten concisely).
