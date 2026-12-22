# High-Impact React Performance Diagnostics

Authority: adapted from `react.dev` (`CC-BY-4.0`) and `vercel-labs/agent-skills` (`MIT`). Official React and project framework docs win on version conflicts.

| Smell | Category | First Fix (After Baseline Measurement) |
| --- | --- | --- |
| Parent fetches, mounts child, child fetches next resource | Waterfall | Hoist parallel loads (`Promise.all` / route loader) |
| `import { Icon } from 'huge-barrel'` pulling hundreds of KB | Bundle | Direct subpath import or `React.lazy` split |
| Typing in top-level input re-renders entire page tree | Re-render | Push input state to leaf component or pass page body as `children` |
| Context provider passes inline `{ user, theme, setOpen }` object | Re-render | Split high-churn state from low-churn context or stabilize value |
| `useSyncExternalStore` `getSnapshot` allocates `{ ...slice }` each call | Infinite loop / storm | Return cached reference until underlying slice changes |
| `useDeferredValue({ query, filters })` passed fresh object in render | Background storm | Pass primitive key or memoized input; debounce network separately |
| `memo(Row)` defeated by `<Row onClick={() => select(id)} style={{...}} />` | Wasted memo | Pass stable handler + primitive `id`, or drop unmeasured `memo` |
| Adding `useMemo`/`useCallback` everywhere in a React Compiler project | Noise | Let React Compiler memoize; intervene only on measured bailouts |
| Mapping 5k+ complex DOM rows with measured commit/scroll jank | Lists | Window/virtualize visible viewport |
| *(RSC apps only)* Passing full ORM entity / secret fields to `'use client'` | RSC payload | Project minimal serializable DTO on server before boundary |

**Measurement gate:** Profile production or CPU-throttled builds (dev Strict Mode double-invokes renders). No before/after metric → `INCOMPLETE`.
