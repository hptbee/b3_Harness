# Async Effects, DOM Teardown & Form Lifecycles

Authority: synthesized in original B3 wording from `react.dev` (`3d9862bc`, CC-BY-4.0) and WHATWG/DOM specifications (`mdn/content` `c67af599`). Load on demand from `../SKILL.md` for async effects, Strict Mode cleanup, browser resource lifecycle, or form handling.

## 1. Request-Identity Race & `AbortError` Guard

Rapid prop changes (`userId: A -> B`) resolve out of order unless every effect run isolates its own lifecycle:

```tsx
useEffect(() => {
  let ignore = false;
  const controller = new AbortController();

  async function load() {
    setStatus('loading');
    try {
      const res = await fetch(`/api/items/${encodeURIComponent(itemId)}`, {
        signal: controller.signal,
      });
      if (!res.ok) throw new Error(`HTTP ${res.status}`);
      const data: unknown = await res.json(); // body read can also throw AbortError
      if (!ignore) {
        setItem(parseItem(data));
        setStatus('success');
      }
    } catch (err) {
      if (ignore || (err instanceof DOMException && err.name === 'AbortError')) return;
      setError(err instanceof Error ? err.message : 'Request failed');
      setStatus('error');
    }
  }

  void load();
  return () => {
    ignore = true;
    controller.abort();
  };
}, [itemId]);
```

- **Never reuse an aborted `AbortController`**; instantiate one per effect execution or user action.
- **Strict Mode (`setup -> cleanup -> setup`):** if double-invocation causes duplicate widgets, broken `<dialog>.showModal()`, or duplicate subscriptions, fix the missing cleanup (`dialog.close()`, `unsubscribe()`, `disconnect()`) — never add `if (didInitRef.current) return`.
- **Non-reactive callbacks in effects:** pass primitive deps rather than fresh object literals; use `useEffectEvent` **only** when the repository's React version supports it, and never list an effect event in the dependency array.

## 2. Browser Resource Cleanup Checklist

| Resource opened in component | Required cleanup on unmount / re-run |
| --- | --- |
| `target.addEventListener(type, fn, { signal })` | Abort the local `AbortController` or call `removeEventListener` with the exact function reference |
| Long-lived external `AbortSignal` listener | Remove listener in `finally` (`{ once: true }` still retains closure memory if the signal never aborts) |
| `ResizeObserver` / `IntersectionObserver` / `MutationObserver` | `observer.disconnect()` |
| `URL.createObjectURL(blobOrFile)` | `URL.revokeObjectURL(objectUrl)` when preview changes or unmounts |
| `setInterval` / `setTimeout` / `requestAnimationFrame` | `clearInterval` / `clearTimeout` / `cancelAnimationFrame` |
| `WebSocket` / `EventSource` / `BroadcastChannel` | `.close()` and ignore late messages after cleanup |

## 3. Controlled, Uncontrolled & Form Submission Boundaries

- **Never flip controlled ↔ uncontrolled:** initialize controlled text state to `''` (never `undefined`) and guard nullable data with `value={draft ?? ''}`; checkboxes use `checked={Boolean(flag)}`.
- **Explicit button types:** inside `<form>`, `<button>` defaults to `type="submit"`. Always write `<button type="button">` for cancel, clear, row-delete, modal, or tab triggers.
- **Submission & error recovery:** disable or guard duplicate submits while pending, surface user-visible error feedback on failure, and **preserve entered form values** when submission fails.
- **React 19 `<form action={fn}>` caveat (React 19+ only):** React automatically resets uncontrolled `<form action>` fields when the Action succeeds. Return validation errors as Action state (`useActionState`) or back `defaultValue` with returned payload so invalid submissions do not wipe user input.
