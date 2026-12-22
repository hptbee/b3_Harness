---
name: accessibility
description: "UI a11y & WCAG 2.2 AA: semantic HTML, keyboard, focus, dialogs, form labels/errors, contrast. Not layout-only CSS or perf."
---

# Accessibility

Build native semantics first; cite exact WCAG 2.2 AA success criteria on defects. Automated linters catch only a fraction of real barriers.

## When to use

- Implementing or reviewing forms, validation errors, modal dialogs, menus/tabs, icon buttons, images, or live status regions
- Keyboard navigation, focus management, screen-reader naming, or contrast audits

## When not to use

- Pure spacing/grid/typography edits with no semantic, focus, contrast, or interactive impact
- Rendering/network performance → `../react-performance/SKILL.md`; React form state/races → `../react-components/SKILL.md`
- Unrequested WCAG AAA audits (scope to 2.2 AA; mark AAA `INCOMPLETE` unless requested)

## Procedure

1. **Native semantics first (WCAG 4.1.2, 2.1.1):** use `<button>` for actions and `<a href>` for navigation (never `<div onClick>`). Set `type="button"` on non-submit buttons inside `<form>`, name icon-only buttons (`aria-label` or visually hidden text), and use `aria-pressed` on toggles.
2. **Form labels & errors (WCAG 1.3.1, 3.3.1, 3.3.2):** pair every control with a visible `<label htmlFor={id}>` using collision-safe IDs (e.g., `useId()`; placeholders ≠ labels; never nest interactive elements/headings inside `<label>`). Link hints/errors via `aria-describedby` and live announcements; don't set `aria-invalid="true"` on untouched empty fields before validation.
3. **Dialogs & composite focus (WCAG 2.1.1, 2.1.2, 2.4.3, 2.4.7):** open modal `<dialog>` via `.showModal()` (`Esc` close + background `inert`; raw `open` does not), omit `tabindex` on `<dialog>`, include a `<button type="button">` close control, and restore focus to the trigger on close. Never use `tabindex > 0`; keep `:focus-visible` indicators and use roving `tabindex` (`0`/`-1`) or `aria-activedescendant` for custom composite widgets.
4. **Media, contrast & motion (WCAG 1.1.1, 1.4.3, 1.4.11, 2.2.2):** informative `alt` vs decorative `alt=""`/`aria-hidden="true"`; 4.5:1 text (3:1 large text/UI boundaries) contrast; pause control for >5s auto-motion (`2.2.2`); honor `prefers-reduced-motion` (`2.3.3` AAA authoring practice — not an AA defect).
5. **Audit reporting:** run configured tools (`axe`, `eslint-plugin-jsx-a11y`, Playwright axe), cite WCAG 2.2 SC IDs, and separate severity from confidence.

## Verification

Match proof to changed UI scope (else `INCOMPLETE`): keyboard-only walkthrough (`Tab`/`Shift+Tab`/`Enter`/`Space`/`Escape`/arrows for interactive controls), programmatic names/error associations (`getByRole`/`getByLabelText` or a11y tree), and configured scan output if present. Unexecuted browser/screen-reader checks → `INCOMPLETE`.

## Failure handling

- No DOM/browser runner available → static semantic review only; mark dynamic focus/contrast `INCOMPLETE`.
- Design-system primitives → still verify consumer wiring (labels, `aria-describedby`, dialog title, icon names, focus return).

## Provenance

ADOPT W3C WCAG 2.2 AA (`research/sources/w3c-wcag.md`); ADAPT WAI-ARIA & WHATWG HTML semantics (`mdn/content` `c67af599`, `react.dev` `3d9862bc`).
