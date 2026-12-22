---
name: react-performance
description: "Measured React perf: waterfalls, bundle, re-renders, lists, RSC payload. Not structure, 3D, a11y, or blind memo."
---

# React performance

Fix measured bottlenecks in impact order. Isolate state structurally before memoizing. Never apply Next.js/RSC rules to non-RSC React apps.

## When to use

- Slow load, client/server request waterfalls, oversized JS bundles, or bloated SSR/RSC payloads
- Profiler-confirmed re-render storms, sluggish input during heavy updates, janking large lists, or expensive render work

## When not to use

- Component hierarchy, state/key identity, forms, or effect cleanup with no measured perf issue → `../react-components/SKILL.md`
- WebGL draw calls, GPU memory, or R3F `useFrame` → `../../threejs/threejs/SKILL.md`
- Keyboard/focus/WCAG → `../accessibility/SKILL.md`
- Copy edits, healthy components, or unprofiled "wrap everything in `useMemo`/`useCallback`" → do not optimize

## Procedure

Follow `../../engineering/performance-engineering/SKILL.md` for baseline/after proof (profile production or CPU-throttled builds; dev Strict Mode double-renders distort timings), then fix by impact:

1. **Waterfalls:** run independent fetches concurrently (`Promise.all`), start loads at route/boundary entry instead of nested child mounts, and skip awaiting unused branches.
2. **Bundle & startup:** avoid barrel imports of heavy libraries, lazy-load heavy secondary views (`React.lazy` + `Suspense`), and keep server-only packages out of client bundles.
3. **Structural isolation & store slices (before memo):** push high-churn state (typing, hover, scroll) to leaf components and pass slow subtrees via `children`. Subscribe to narrow store slices; `useSyncExternalStore` `getSnapshot` must return a cached immutable reference (`Object.is`-stable) plus `getServerSnapshot` on SSR.
4. **Concurrent responsiveness (`React 18+`):** wrap heavy non-urgent updates in `startTransition` (never wrap controlled text-input state; re-wrap updates after `await`), or pass primitive/stable values to `useDeferredValue` (does not dedupe network fetches).
5. **Client caching & dedupe:** reuse the repo's query cache or dedupe in-flight requests and abort superseded queries.
6. **Large lists:** virtualize/window **only** measured large lists causing commit or scroll jank — never 20-row tables.
7. **Compute, `memo` & React Compiler:** check `package.json`/build config first — if **React Compiler** is enabled, skip new boilerplate `memo`/`useMemo`/`useCallback` unless stabilizing effect deps or fixing a measured bailout. Otherwise memoize last around profiler-proven expensive subtrees (without inline object/callback props defeating `memo()`).
8. **SSR / RSC boundaries (only when repo uses RSC/Next):** serialize minimal plain DTOs across `'use client'` module boundaries (never fat DB rows), avoid request-scoped module globals, and use framework per-request `cache()` where supported.

Open [`references/checklist.md`](references/checklist.md) for diagnostic smells.

## Verification

Before/after evidence from React Profiler (commit duration / rendered fibers), bundle size output, or Network waterfall timing. Without measurement → `INCOMPLETE`, never `"optimized"`.

## Failure handling

- Next.js / RSC APIs (`cache()`, `after()`, `'use client'`, `'use server'`) and React Compiler are **stack- and version-sensitive** — skip in generic SPA/Vite projects.
- No Profiler/bundle metric available → report structural diagnosis only, labeled `INCOMPLETE`.

## Provenance

ADAPT `react.dev` (`3d9862bc`, CC-BY-4.0) and `vercel-labs/agent-skills` `react-best-practices` impact ordering (`18e8440f`, MIT; generalized for framework-neutral React).
