---
name: react-performance
description: "Measured React perf: waterfalls, bundle, re-renders, lists, RSC payload. Not structure, 3D, a11y, or blind memo."
---

# React performance

Fix measured bottlenecks in impact order. Isolate state structurally before memoizing. Never apply Next.js/RSC rules to non-RSC React apps.

## When to use

- Slow load, request waterfalls, oversized JS bundles, or bloated SSR/RSC payloads
- Profiler-confirmed re-render storms, input lag during heavy updates, or janking large lists

## When not to use

- Component structure, state/key identity, forms, or effect cleanup with no perf issue → `../react-components/SKILL.md`
- WebGL draw calls, GPU memory, or R3F `useFrame` → `../../threejs/threejs/SKILL.md`
- Keyboard/focus/WCAG → `../accessibility/SKILL.md`
- Healthy components or unprofiled "wrap everything in `useMemo`/`useCallback`" → do not optimize

## Procedure

Follow `../../engineering/performance-engineering/SKILL.md` for baseline/after proof (profile production or CPU-throttled builds; dev Strict Mode double-renders distort timings), then fix by impact:

1. **Waterfalls:** run independent fetches concurrently (`Promise.all`), start loads at route/boundary entry instead of nested child mounts, and skip awaiting unused branches.
2. **Bundle:** avoid heavy barrel imports, lazy-load secondary views (`React.lazy` + `Suspense`), and keep server-only packages out of client bundles.
3. **Structural isolation & store slices (before memo):** push high-churn state (typing/hover/scroll) to leaves and pass slow subtrees via `children`. Subscribe to narrow slices; `useSyncExternalStore` `getSnapshot` must return a cached `Object.is`-stable reference (plus `getServerSnapshot` on SSR).
4. **Concurrent responsiveness (`React 18+`):** wrap heavy non-urgent updates in `startTransition` (never controlled text-input state; re-wrap after `await`), or pass primitive/stable values to `useDeferredValue` (does not dedupe fetches).
5. **Caching & large lists:** reuse repo query cache / abort superseded requests; virtualize **only** measured large lists causing commit/scroll jank.
6. **Memo & React Compiler:** check `package.json`/build config first — if **React Compiler** is enabled (in Vite, SPA, or framework apps), skip boilerplate `memo`/`useMemo`/`useCallback` unless fixing a measured bailout or stabilizing an effect dep. Otherwise memoize last around profiler-proven expensive subtrees.
7. **SSR / RSC (only when repo uses RSC/Next):** serialize minimal plain DTOs across `'use client'` boundaries (never fat DB rows) and use per-request `cache()` where supported.

Open [`references/checklist.md`](references/checklist.md) for diagnostic smells.

## Verification

Before/after evidence matching the bottleneck: React Profiler (commit duration / rendered fibers), bundle size output, or Network waterfall timing. Without measurement → `INCOMPLETE`.

## Failure handling

- **Stack/version gates:** Next.js/RSC APIs (`cache()`, `after()`, `'use client'`, `'use server'`) apply **only** in RSC-enabled apps (skip in non-RSC SPAs); React Compiler rules apply **whenever** the project enables React Compiler (including SPA/Vite), not only Next.js.
- No Profiler/bundle metric available → report structural diagnosis only as `INCOMPLETE`.

## Provenance

ADAPT `react.dev` (`3d9862bc`, CC-BY-4.0) and `vercel-labs/agent-skills` `react-best-practices` impact ordering (`18e8440f`, MIT; generalized for framework-neutral React).
