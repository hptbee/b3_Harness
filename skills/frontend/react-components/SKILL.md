---
name: react-components
description: "React components, state placement, composition, forms, hooks, useEffect deps, stale closures, async cleanup. Not for perf, a11y, or Three.js."
---

# React components and hooks

Structure UI from data. Place state at the lowest common ancestor. Derive values in render; reserve effects for external systems.

## When to use

- Mockup → hierarchy, monolith splits, forms, lists, compound components
- State ownership ("where should this state live?"), derived state vs copied props
- `useEffect` loops, deps, stale closures, async fetch abort/races, hook identity

## When not to use

- Waterfalls, bundle/RSC payload, profiler-proven re-renders → `react-performance`
- Keyboard/focus/WCAG → `accessibility`; Canvas/WebGL/R3F `useFrame` → `threejs`

## Procedure

1. **Data-driven tree, static first:** break UI to match the data model (Thinking in React) with props only before adding state/effects.
2. **Minimal state & derive in render:** store only what changes over time; compute derived values during render — **never** `useEffect` + `setState` to mirror props/state.
3. **State ownership:** keep state at the lowest common ancestor with callbacks up; avoid duplicated state and Context for a single child.
4. **Composition:** prefer children/slots over boolean-prop explosion (`isCompact && isHero && showBadge`); split files only for clear responsibilities ([`references/composition.md`](references/composition.md)).
5. **No components defined inside components:** inner declarations remount state each render.
6. **External-system effects only:** sync only with external systems (DOM, subscriptions, fetch) and pair setup with cleanup (unsubscribe/abort).
7. **Honest effect deps:** list everything the effect reads — no linter lies; stabilize objects/functions only for a real retrigger reason.
8. **Async effects:** abort on unmount, guard stale-response races (ignore outdated results), and handle promise rejections.
9. **Memo (`useMemo`/`useCallback`):** use only when measured or for a real referential child contract; blanket memoization is noise.

## Progressive disclosure

- [`references/composition.md`](references/composition.md)
- Official: https://react.dev/learn/thinking-in-react and https://react.dev/learn/you-might-not-need-an-effect

## Verification

Render static tree + interact across `loading|empty|error|success` states (verifying controls wire to real handlers/persistence), or reproduce the hook/effect bug (double-fetch, loop, stale UI) and show it fixed via component test or screenshot; else `INCOMPLETE`.

## Failure handling

- Existing class components → follow project patterns; don't rewrite without mandate.
- React 19 `use()` / compiler → **version-sensitive**; follow project docs.
- Server vs Client Components → Server Components cannot run client hooks; move the client boundary per repo conventions.

## Provenance

ADOPT react.dev (Thinking in React; You Might Not Need an Effect). ADAPT Vercel composition-patterns (boolean props, compound components).
