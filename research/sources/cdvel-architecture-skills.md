# Architecture Skills (`cdvel/architecture-skills`)

## Source
- Repository: `https://github.com/cdvel/architecture-skills.git`
- Pinned commit: `fb1be75f5ba572f718a90e1a82dc34f0f543b7fb`
- License: `MIT` (`LICENSE`, Cesar D. Velandia)

## Inspected Patterns
- `skills/adr-md/SKILL.md` & `references/template.md`: lightweight ADR significance check vs heavy 14-field YAML/markdown ADR template.
- `skills/architecture-md/SKILL.md` & `references/{sections,quality}.md`: 19-section `ARCHITECTURE.md` generation templates.
- `skills/{brief,glossary-md}/SKILL.md`: project brief & glossary generators.

## B3 Synthesis Verdict
- **ADAPT** (`simplest-correct/references/architecture-checklist.md`): distilled lightweight ADR decision gate (hard-to-reverse + surprising + real trade-off; 1-way vs 2-way door; supersede-never-rewrite) for product repos.
- **REJECT**: Heavy multi-section architecture/glossary doc generation ceremony on ordinary engineering tasks.
