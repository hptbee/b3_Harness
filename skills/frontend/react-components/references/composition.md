# Composition & Version Boundaries

Authority: adapted from `vercel-labs/agent-skills` (`composition-patterns`, MIT) and `react.dev` (`CC-BY-4.0`). Project React version wins.

## Prefer

- **Compound parts:** `<Select><Select.Trigger /><Select.List /></Select>` when subparts share implicit control state.
- **Explicit variants:** `<PrimaryButton />` / discriminated variant union instead of `isPrimary` + five conflicting boolean flags.
- **`children` / named JSX slots:** pass `<Layout sidebar={<Nav />}>` before inventing `renderSidebar={() => ...}` unless the parent must supply render-time arguments.

## Avoid

- Boolean prop matrices encoding mutually exclusive UI states (`isLoading && isError && isCompact`).
- Context providers created solely to avoid passing 2–3 props one level down.
- Defining helper components inside another component's render body (creates a new component type every render, destroying child state and DOM focus).

## React 18 vs React 19 Boundaries (Check `package.json`)

- **`ref` prop:** React 19 passes `ref` as a standard prop (`forwardRef` is unnecessary in React 19+); keep `forwardRef` in React 18 repos.
- **`use(resource)`:** React 19+ only. `use(promise)` requires a promise cached across renders (from a Suspense-compatible cache/framework, never `fetch()` created raw inside render) and cannot be called inside `try/catch`.
- **Client / Server split (RSC repos only):** `'use client'` marks the module-graph boundary from server into client bundle; keep interactive hooks at leaf client components and pass server-rendered subtrees through `children` slots so server trees stay out of client state logic.
