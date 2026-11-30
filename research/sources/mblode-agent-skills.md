# Matthew Blode Agent Skills (`mblode/agent-skills`)

## Source
- Repository: `https://github.com/mblode/agent-skills.git`
- Pinned commit: `56bf97e8f6078bfada4c91c23fcf7c14b6e84a07`
- License: `MIT` (`LICENSE.md`, Matthew Blode)

## Inspected Patterns
- `skills/codebase-architecture/{SKILL.md,references/{vocabulary,deepening-existing,distributed-correctness,enforcement-ladder,guardrail-tooling,contagion-markers,verification-tiers,domain-language,brief-conventions,api-design}.md}`: deletion test, 2-adapter seam rule, dependency direction, 1-writer state ownership, fail-open/closed defaults, DB outbox before extra queues, 4-rung guardrail enforcement ladder + prove-it-bites + deliberate-simplification markers.
- `skills/tidy/{SKILL.md,references/{context-errors,test-gate,ai-slop-patterns}.md}`: removed-line invariant check, ignorance vs paranoia diff-vs-system audit (reimplemented helpers, duplicate domain rules, settled-value paranoia), 5-point test-value gate, and AI padding detection.
- `skills/agent-skills-creator/references/{authoring-tips,capability-delta}.md`: total frontmatter listing budget awareness, front-loaded triggers, cutting generic model competence.
- `skills/{app-verification,test-audit,agent-ready-repo}/SKILL.md`: repo-level audit/harness campaigns.

## B3 Synthesis Verdict
- **ADAPT**: Adapted architecture/boundary/guardrail/test-gate/context-budget methods into `simplest-correct/references/architecture-checklist.md`, `testing-strategy/references/test-quality.md`, `code-review/references/residue-checklist.md`, and frontmatter optimization (`WS7`).
- **DEFER / REJECT**: Standalone `tidy` (overlaps B3 `code-review` + `refactoring`) and heavy `app-verification` / `agent-ready-repo` scaffolding catalogs.
