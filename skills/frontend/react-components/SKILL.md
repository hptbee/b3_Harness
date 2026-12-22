---
name: react-components
description: "React tree, state/key identity, forms, hooks, useEffect cleanup & async races. Not perf, a11y, 3D, or trivial TSX edits."
---

# React components and hooks

Model UI from data. Keep minimal state at the lowest common ancestor, derive in render, and reserve effects for external systems.

## When to use

- Component hierarchy, composition slots, forms, and `loading|empty|error|success` states
- State ownership, selected-ID vs copied objects, `key` resets, `useEffect` deps, Strict Mode cleanup, stale closures, and async fetch/abort races

## When not to use

- Trivial TSX renames, static copy edits, or CSS-only tweaks → edit directly
- Measured waterfalls, bundle/RSC payload, or re-render storms → `../react-performance/SKILL.md`
- Keyboard/focus/WCAG → `../accessibility/SKILL.md` (compose on forms/dialogs); WebGL/R3F `useFrame` → `../../threejs/threejs/SKILL.md`

## Procedure

1. **Minimal state & derivation:** store IDs (`selectedId`), not copied objects or derivable fields; never mutate state in place or use `useEffect` + `setState` to mirror props/state.
2. **Identity & `key`:** never declare components inside render. Use stable IDs for list keys (never `Math.random()` or index on stateful/reorderable items); pass `key={entityId}` to reset subtree state instead of an effect.
3. **Placement & composition:** lift state only to the nearest common parent; prefer `children`/compound parts over boolean-prop matrices ([`references/composition.md`](references/composition.md)); reuse repo query/router/form libraries before custom `useEffect` fetchers.
4. **Effects & Strict Mode:** sync only external systems (`addEventListener(..., { signal })`, `ResizeObserver.disconnect()`, `URL.revokeObjectURL()`, timers, subscriptions). Keep `setup → cleanup → setup` idempotent — never mask leaks with a `useRef` run-once guard.
5. **Deps & async races:** keep deps honest. Per async run, pair `let ignore = false` + `AbortController`, abort in cleanup, ignore `AbortError`, and commit only when `!ignore` ([`references/async-effects-and-forms.md`](references/async-effects-and-forms.md)).
6. **Forms:** never flip controlled (`value ?? ''`) ↔ uncontrolled (`defaultValue` + `name`); set `type="button"` on non-submit `<form>` buttons, guard double-submit, and preserve input on error (in React 19 `<form action>`, non-throwing Actions reset uncontrolled fields unless restored via `defaultValue`, controlled state, or explicit `onSubmit`).
7. **Memo:** use `useMemo`/`useCallback` only for real referential contracts or measured cost (skip churn under React Compiler).

## Verification

Match proof to changed behavior (else `INCOMPLETE`):
- **Stateful UI / forms:** executed test covering changed states, invalid-submit value preservation, and intended reset on success.
- **Effects, races & cleanup:** executed test or trace reproducing rapid selection switches, Strict Mode remount/unmount, or abort teardown. **Never accept a static screenshot alone as proof for temporal, hook, race, or handler bugs.**

## Failure handling

- Class components or custom stores → follow repo patterns; don't rewrite out of scope.
- React 19 (`<form action>`, `useActionState`, `use()`, `ref`-as-prop, `useEffectEvent`) and RSC `'use client'` are version/stack-gated — check `package.json`.

## Provenance

ADOPT `react.dev` (`3d9862bc`, CC-BY-4.0); ADAPT `vercel-labs/agent-skills` (`18e8440f`, MIT) & DOM specs (`mdn/content` `c67af599`).
