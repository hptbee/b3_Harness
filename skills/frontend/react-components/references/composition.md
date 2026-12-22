# Composition & React 18/19 Boundaries

Authority: adapted from `vercel-labs/agent-skills` (`composition-patterns`, MIT) and `react.dev` (`3d9862bc`, CC-BY-4.0). Project React version wins.

- **Prefer** compound parts (`<Select><Select.Trigger /><Select.List /></Select>`), explicit variant components/unions, and `children`/named JSX slots (`<Layout sidebar={<Nav />}>`) over mutually exclusive boolean-prop matrices (`isLoading && isError && isCompact`).
- **Avoid** Context solely to skip 2–3 props one level down, or inner components defined inside render (remounts and destroys child state/focus every render).
- **React 18 vs 19 (`package.json`):** React 19 passes `ref` as a prop (`forwardRef` stays for React 18). `use(promise)` (React 19+) requires a render-cached Suspense promise (never raw `fetch()` in render) and cannot sit inside `try/catch`. In RSC apps only, push `'use client'` to interactive leaves and pass server subtrees via `children`.
