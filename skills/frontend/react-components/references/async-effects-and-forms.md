# Async Effects, DOM Teardown & Form Lifecycles

Authority: synthesized in original B3 wording from `react.dev` (`3d9862bc`, CC-BY-4.0) and WHATWG/DOM specs (`mdn/content` `c67af599`). Load on demand from `../SKILL.md`.

## 1. Request-Identity Race & `AbortError` Guard

```tsx
useEffect(() => {
  let ignore = false;
  const controller = new AbortController();
  async function load() {
    try {
      const res = await fetch(`/api/items/${encodeURIComponent(itemId)}`, { signal: controller.signal });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data: unknown = await res.json(); // body read can also throw AbortError
      if (!ignore) setItem(parseItem(data));
    } catch (err) {
      if (ignore || (err instanceof DOMException && err.name === 'AbortError')) return;
      setError(err instanceof Error ? err.message : 'Request failed');
    }
  }
  void load();
  return () => { ignore = true; controller.abort(); };
}, [itemId]);
```

- Instantiate a fresh `AbortController` per effect run or action; never reuse an aborted controller.
- **Strict Mode (`setup -> cleanup -> setup`):** fix missing cleanup (`dialog.close()`, `disconnect()`, `unsubscribe()`) — never add `if (didInitRef.current) return`.
- Use `useEffectEvent` only when supported by the repo's React version; never list it in deps.

## 2. Browser Resource Teardown

| Resource | Cleanup on unmount / re-run |
| --- | --- |
| `addEventListener(type, fn, { signal })` | Abort local `AbortController` (or exact `removeEventListener`); on long-lived external `AbortSignal`, remove in `finally` (`{ once: true }` retains closure if never aborted) |
| `ResizeObserver` / `IntersectionObserver` / `MutationObserver` | `observer.disconnect()` |
| `URL.createObjectURL(blob)` | `URL.revokeObjectURL(url)` on change/unmount |
| `setInterval` / `setTimeout` / `requestAnimationFrame` | `clearInterval` / `clearTimeout` / `cancelAnimationFrame` |
| `WebSocket` / `EventSource` / `BroadcastChannel` | `.close()` and ignore late messages after cleanup |

## 3. Controlled, Uncontrolled & React 19 Form Action Reset

- **Never flip controlled ↔ uncontrolled:** initialize controlled inputs to `''` (`value={draft ?? ''}`, `checked={Boolean(flag)}`).
- **Explicit button types:** `<button>` inside `<form>` defaults to `type="submit"`; use `<button type="button">` for cancel/clear/row actions.
- **React 19 `<form action={fn}>` reset trap (verified against `react.dev` `form.md`):** React resets all uncontrolled fields to their `defaultValue` (empty if unset) whenever an Action completes **without throwing** — including returning a validation error object from `useActionState`. Returning errors via `useActionState` alone **does not** preserve uncontrolled inputs!
  - **Preserve invalid input:** return the submitted field values in Action state and bind `defaultValue={state.values.email}` (clearing `state.values` to `''` on success when reset is intended), **or** use controlled state, **or** handle submission explicitly via `onSubmit` with `e.preventDefault()` (calling `requestFormReset(form)` or `form.reset()` only on success).
