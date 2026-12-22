---
name: react-components
description: "React tree, state/key identity, forms, hooks, useEffect cleanup & async races. Not perf, a11y, 3D, or trivial TSX edits."
---

# React components and hooks

Structure UI from data. Keep minimal state at the lowest common ancestor, derive values in render, and reserve effects for external systems.

## When to use

- Hierarchy, splits, compound slots, forms, and `loading|empty|error|success` states
- State ownership, selected-ID vs copied objects, `key` reset vs unstable keys
- `useEffect` deps, Strict Mode cleanup, stale closures, async fetch/abort races, and DOM teardown

## When not to use

- Trivial TSX renames, static copy edits, or CSS-only styling → edit directly
- Waterfalls, bundles, RSC payloads, or measured re-renders → `../react-performance/SKILL.md`
- Keyboard/focus/WCAG → `../accessibility/SKILL.md` (compose on forms/dialogs); WebGL/R3F `useFrame` → `../../threejs/threejs/SKILL.md`

## Procedure

1. **Data-driven tree & immutability:** model props from data first; never mutate state objects/arrays in place.
2. **Minimal state, derive in render:** store IDs (`selectedId`), not copied objects or derived fields — **never** `useEffect` + `setState` to mirror props/state.
3. **Component & `key` identity:** never define inner components. Use stable IDs for list keys (never `Math.random()` or array index on reorderable/stateful items); pass `key={entityId}` to reset subtree state on selection change instead of an effect.
4. **State placement & composition:** lift shared state only to the nearest common parent; prefer `children`/compound parts over boolean-prop matrices ([`references/composition.md`](references/composition.md)).
5. **Existing conventions:** reuse repo query/router/form libraries before custom `useEffect` fetchers.
6. **External effects & Strict Mode:** sync only external systems (`addEventListener(..., { signal })`, `ResizeObserver.disconnect()`, `URL.revokeObjectURL()`, timers, subscriptions). Keep `setup → cleanup → setup` idempotent — **never** mask remount leaks with a `useRef` run-once guard.
7. **Honest deps & async races:** list every reactive value read (no lint lies). Per async run, pair `let ignore = false` + `AbortController`, abort in cleanup, ignore `AbortError`, and commit state only when `!ignore` ([`references/async-effects-and-forms.md`](references/async-effects-and-forms.md)).
8. **Forms:** keep inputs controlled (`value ?? ''` + `onChange`, never flipping `undefined ↔ string`) or uncontrolled (`defaultValue` + `name`); set `type="button"` on non-submit `<form>` buttons, guard double-submit, and preserve input on error.
9. **Memo (`useMemo`/`useCallback`):** use only for real referential contracts or measured cost (skip churn under React Compiler).

## Progressive disclosure

- [`references/composition.md`](references/composition.md) — compound slots & React 18 vs 19 `ref`/`use()`
- [`references/async-effects-and-forms.md`](references/async-effects-and-forms.md) — async race/`AbortError`, DOM cleanup, forms/Actions

## Verification

Match proof to the behavior changed (else `INCOMPLETE`):
- **Stateful UI / forms:** executed test across `loading|empty|error|success`, submit/error recovery, and handler wiring.
- **Effects, races & cleanup:** executed test or trace reproducing rapid selection switches, unmount/Strict Mode remount, or abort teardown. **Never accept a static screenshot alone as proof for temporal, hook, race, or handler bugs.**

## Failure handling

- Class components or custom stores → follow repo patterns; don't rewrite out of scope.
- React 19 (`<form action>`, `useActionState`, `use()`, `ref`-as-prop, `useEffectEvent`, React Compiler) and RSC `'use client'` are **version- and stack-sensitive** — check `package.json`.

## Provenance

ADOPT `react.dev` (`3d9862bc`, CC-BY-4.0). ADAPT `vercel-labs/agent-skills` (`18e8440f`, MIT) and WHATWG/ECMA lifecycle facts (`mdn/content` `c67af599`, original B3 prose).
