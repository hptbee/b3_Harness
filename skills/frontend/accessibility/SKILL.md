---
name: accessibility
description: "UI a11y & WCAG 2.2 AA: semantic HTML, keyboard, focus, dialogs, form labels/errors, contrast. Not layout-only CSS or perf."
---

# Accessibility

Build accessible semantics first; cite exact WCAG 2.2 AA success criteria when reporting defects. Automated linters catch only a fraction of real barriers.

## When to use

- Implementing or reviewing forms, validation errors, modal dialogs, menus/tabs, buttons, images, or live status regions
- Keyboard navigation, focus management, screen-reader naming, or contrast checks ("is this accessible?")

## When not to use

- Pure visual spacing/grid/typography edits with no semantic, focus, contrast, or interactive impact
- Rendering/network performance → `../react-performance/SKILL.md`
- Unrequested WCAG AAA conformance claims (scope to 2.2 AA; mark AAA `INCOMPLETE` unless explicitly audited)

## Procedure

1. **Use native semantic elements first (WCAG 4.1.2, 2.1.1):**
   - Use `<button>` for actions and `<a href>` for navigation — never `<div onClick>` or `<span onClick>`. Set explicit `type="button"` on non-submit buttons inside `<form>`, provide an accessible name on icon-only buttons (`aria-label` or visually hidden text), and use `aria-pressed` for toggle buttons.
2. **Programmatic form labels, hints & error recovery (WCAG 1.3.1, 3.3.1, 3.3.2):**
   - Pair every control with a visible `<label htmlFor={id}>` using collision-safe IDs (e.g., React `useId()`) — placeholders are not labels, and never nest interactive links/buttons or headings inside `<label>`.
   - Associate helper text and validation errors via `aria-describedby` (and live announcement on submit/blur failure); do **not** set `aria-invalid="true"` on untouched empty fields before validation runs.
3. **Dialogs & composite keyboard focus (WCAG 2.1.1, 2.1.2, 2.4.3, 2.4.7):**
   - Open modal `<dialog>` elements via `.showModal()` (grants `Esc` close and background `inert`; toggling raw `open` does not), never place `tabindex` on `<dialog>` itself, include an explicit close `<button type="button">`, and restore focus to the invoking trigger on close.
   - Never use `tabindex > 0`. Keep visible `:focus-visible` indicators (never unconditional `outline: none`), and use roving `tabindex` (`0` active, `-1` peers) or `aria-activedescendant` for custom composite widgets (tabs, listboxes, menus).
4. **Media, contrast & motion (WCAG 1.1.1, 1.4.3, 1.4.11, 2.2.2):**
   - Give informative images concise `alt` text and decorative graphics `alt=""` or `aria-hidden="true"`. Meet 4.5:1 text (3:1 large text and UI/focus boundaries) contrast, allow pausing >5s auto-motion (`2.2.2`), and honor `prefers-reduced-motion` (`2.3.3` AAA authoring practice — not an AA defect).
5. **Audit & defect reporting:** run project automated checks if configured (`axe`, `eslint-plugin-jsx-a11y`, Playwright axe) and record exact command + manual keyboard/focus walkthrough; cite **WCAG 2.2 SC IDs** and separate severity from confidence (`../../engineering/code-review/SKILL.md`).

## Verification

Verify keyboard-only operation (`Tab`, `Shift+Tab`, `Enter`/`Space`, `Escape`, arrow keys where applicable), programmatic accessible names/error associations (DOM/RTL `getByRole`/`getByLabelText` or accessibility tree), plus automated scan output if present. Unexecuted browser/screen-reader checks → `INCOMPLETE`, never `"looks accessible"`.

## Failure handling

- No DOM/browser test runner available → static semantic review only; mark dynamic focus/contrast verification `INCOMPLETE`.
- Third-party design-system primitives ("accessible by default") → still verify consumer wiring (labels, `aria-describedby`, dialog title, icon button names, focus return).

## Provenance

ADOPT W3C WCAG 2.2 AA (`research/sources/w3c-wcag.md`) as citation standard; ADAPT WAI-ARIA & WHATWG HTML element semantics (`mdn/content` `c67af599` & `react.dev` `3d9862bc`, original B3 prose).
