# Cursor Plugins Catalog (`cursor/plugins`)

## Source & License Verification
- Repository: `https://github.com/cursor/plugins.git`
- Pinned commit: `4d5593ed7f5d978ab643800443aad3d8c131d289`
- **License boundary:** Repository root has **no** root `LICENSE` file (`NO_LICENSE_FILE`). Only sub-plugins carrying verified per-plugin `MIT` `LICENSE` files (`pstack/LICENSE`, `thermos/LICENSE`, `cursor-team-kit/LICENSE`) were cited; unlicensed plugins were excluded from text or pattern reuse.

## Inspected MIT Sub-Plugin Patterns
- `pstack` (`MIT`): `benchmark-checklist` & `principle-explain-the-number` & `poteto-mode/playbooks/perf-issue.md` (profiler-first hierarchy, Amdahl ceiling, >=5 interleaved A/B runs with median+range, noise-floor inconclusive gate); `blast-radius` ("1 safety fact" + downstream non-grep wire/DB/flag trace); `principle-encode-lessons-in-structure`, `principle-subtract-before-you-add`, `principle-test-behavior-not-implementation`, `principle-make-operations-idempotent`, `principle-separate-before-serializing-shared-state`.
- `cursor-team-kit` (`MIT`): `verify-this` (falsifiable before/after baseline comparison emitting `INCONCLUSIVE` on confounds).
- `thermos` (`MIT`): `thermo-nuclear-code-quality-review` (structural simplification lens over cosmetic churn).
- Rejected (`MIT`): `ralph-loop` / cron PR loops (host-coupled polling) and 1000-LOC mechanical blocking rules (`LOC` alone != overengineering).

## B3 Synthesis Verdict
- **ADAPT** (`performance-engineering`, `code-review`, `refactoring`, `verification`, `api-design`, `research-engineering-patterns`): Clean-room synthesis adapted to B3's concise skill format, zero-retired-terminology policy, and per-subfolder license verification rule.
