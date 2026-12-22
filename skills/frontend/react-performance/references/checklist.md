# High-Impact React Performance Diagnostics

Authority: adapted from `react.dev` (`3d9862bc`, CC-BY-4.0) and `vercel-labs/agent-skills` (`18e8440f`, MIT). Profile production/throttled builds first; no before/after metric → `INCOMPLETE`.

| Smell | Category | First Fix |
| --- | --- | --- |
| Parent fetches, mounts child, child fetches next resource | Waterfall | Hoist parallel loads (`Promise.all` / route loader) |
| `import { Icon } from 'huge-barrel'` inflating bundle | Bundle | Direct subpath import or `React.lazy` |
| Top-level input re-renders entire page tree | Re-render | Push input state to leaf or pass body as `children` |
| Context provider passes fresh `{ user, setOpen }` object | Re-render | Split high-churn state or stabilize provider value |
| `useSyncExternalStore` `getSnapshot` returns fresh `{ ...s }` | Infinite loop | Cache snapshot reference until slice changes |
| `useDeferredValue({ query, filters })` passed fresh object | Background storm | Pass primitive/stable key; dedupe fetches separately |
| `memo(Row)` defeated by inline `onClick`/`style` props | Wasted memo | Stabilize props or drop unmeasured `memo` |
| Blanket `useMemo`/`useCallback` with React Compiler enabled | Noise | Let compiler memoize; fix only measured bailouts |
| Measured commit/scroll jank on 5k+ DOM rows | Lists | Virtualize visible viewport |
| *(RSC apps only)* Fat ORM row crossed into `'use client'` | RSC payload | Project minimal serializable DTO on server |
