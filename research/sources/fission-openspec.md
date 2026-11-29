# Fission OpenSpec (`Fission-AI/OpenSpec`)

## Source
- Repository: `https://github.com/Fission-AI/OpenSpec.git`
- Pinned commit: `bf31e0b5d18a225809daff8c65d2f081d5178c97`
- License: `MIT` (`LICENSE`, FISSION AI INC)

## Inspected Patterns
- `docs/writing-specs.md` & `schemas/spec-driven/templates/spec.md`: single-behavior scenarios covering positive, error/negative, boundary, and measurable NFR expectations.
- `docs/editing-changes.md` & `src/utils/requirement-diff.ts`: delta classification (`defect` vs `intent-change`, `update in-place` vs `new run`) isolating impact on modified requirements.
- `docs/reviewing-changes.md`: spec-to-implementation completeness review before closeout.
- `schemas/spec-driven/schema.yaml` & `docs/workflows.md`: dedicated CLI engine injecting `<context>` blocks and enforcing mandatory spec artifacts per change.

## B3 Synthesis Verdict
- **ADAPT** (`planning/references/spec-planning.md`, `ship.md`, `ship-resume.md`): behavioral ACs (positive + negative/NFR) for `>=M` / `>=MEDIUM`-risk tasks and selective mid-run delta invalidation preserving unaffected verified tasks/receipts.
- **REJECT**: Dedicated external spec engine and mandatory `<context>` prompt injection (`always-on` bloat).
